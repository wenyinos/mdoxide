#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::only_used_in_recursion)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::needless_range_loop)]

use super::*;

pub(super) fn mark_line_modified(edit_state: &mut EditState, line: usize) {
    if let Some(node) = edit_state.nodes.iter_mut().find(|n| n.start_line == line) {
        node.modified = true;
    } else {
        let id = edit_state.add_node(String::new(), line, line);
        if let Some(node) = edit_state.get_node_mut(id) {
            node.modified = true;
        }
    }
}

/// Write a session block buffer to source (headings, paragraphs, list items, formatted variants).
///
/// For [`BlockRef::TableCell`] the buffer is not committed directly — the cell text lives in the
/// `EditableTable` widget, not in `BlockEditState`. Instead this records a one-shot force-commit
/// signal so the table flushes its buffered edits on its next render.
pub(super) fn write_session_block_to_source(
    ctx: &egui::Context,
    block: BlockRef,
    state: &rendered_session::BlockEditState,
    source: &mut String,
    edit_state: &mut EditState,
) {
    match block {
        BlockRef::Heading { line, .. } => {
            let commit_level = heading_level_from_source(source, line);
            update_source_line(source, line, &format_heading(&state.text, commit_level));
            mark_line_modified(edit_state, line);
        }
        BlockRef::Paragraph { line } | BlockRef::FormattedParagraph { line, .. } => {
            let end_line = edit_state
                .nodes
                .iter()
                .find(|n| n.start_line == line)
                .map(|n| n.end_line)
                .unwrap_or(line);
            update_source_range(source, line, end_line, &state.text);
            mark_line_modified(edit_state, line);
        }
        BlockRef::ListItem { line, .. } | BlockRef::FormattedListItem { line, .. } => {
            let text = state.text.replace('\n', "");
            let end_line = edit_state
                .nodes
                .iter()
                .find(|n| n.start_line == line)
                .map(|n| n.end_line)
                .unwrap_or(line);
            update_source_range(source, line, end_line, &text);
            mark_line_modified(edit_state, line);
        }
        BlockRef::TableCell { table_line, .. } => {
            // Table cell text is owned by EditableTable, not BlockEditState. Signal the
            // table to flush dirty edits on its next render so leaving a cell for a
            // heading/paragraph/list item commits buffered cell changes synchronously.
            crate::markdown::widgets::signal_table_force_commit(
                ctx,
                current_rendered_tab_id(),
                table_line,
            );
        }
    }
}

/// Commit a session block to source and enqueue one logical undo step (see `rendered_commit_undo`).
pub(super) fn commit_session_block(
    ctx: &egui::Context,
    block: BlockRef,
    state: &rendered_session::BlockEditState,
    source: &mut String,
    edit_state: &mut EditState,
) {
    log::trace!("commit_block: {:?}", block);
    if matches!(block, BlockRef::TableCell { .. }) {
        // Table flush may not mutate source on this frame; undo is recorded when the table
        // writes markdown in `render_table`.
        write_session_block_to_source(ctx, block, state, source, edit_state);
        return;
    }
    rendered_commit_undo::record_source_commit(ctx, source, |source| {
        write_session_block_to_source(ctx, block, state, source, edit_state);
    });
}

/// Switch active block and break the undo group before committing the previous block.
pub(super) fn session_switch_to_ui(
    ui: &mut Ui,
    session: &mut RenderedEditSession,
    block: BlockRef,
    activation: PendingActivation,
    source: &mut String,
    edit_state: &mut EditState,
) {
    rendered_commit_undo::mark_break_before_next_commit(ui.ctx());
    let ctx = ui.ctx().clone();
    let mut commit = |block: BlockRef, state: &rendered_session::BlockEditState| {
        commit_session_block(&ctx, block, state, source, edit_state);
    };
    session.switch_to_ui(ui, block, activation, &mut commit);
}

/// Reload a formatted block's session buffer from source (Escape / discard path).
pub(super) fn reload_formatted_block_from_source(
    block: BlockRef,
    state: &mut rendered_session::BlockEditState,
    source: &str,
    edit_state: &EditState,
) {
    match block {
        BlockRef::FormattedParagraph { line, .. } => {
            let end_line = edit_state
                .nodes
                .iter()
                .find(|n| n.start_line == line)
                .map(|n| n.end_line)
                .unwrap_or(line);
            state.text = extract_paragraph_content(source, line, end_line);
        }
        BlockRef::FormattedListItem { line, .. } => {
            state.text = extract_list_item_content(source, line);
        }
        _ => {}
    }
}

/// Stable Id for the per-frame "active block was clicked" flag.
///
/// Must be stable across all `ui` scopes — `ui.id()` differs depending on
/// `ui.horizontal/vertical/scope` nesting depth, so deriving the key from `ui.id()`
/// caused writes (from deeply nested blocks) and reads (from the outer
/// `session_dismiss_if_clicked_outside` scope) to land on different keys. Only one
/// rendered editor renders per frame, so a process-global Id is safe.
pub(super) fn session_active_clicked_key(_ui: &Ui) -> egui::Id {
    egui::Id::new("mdoxide_rendered_session_active_clicked")
}

pub(super) fn note_session_active_clicked(
    ui: &mut Ui,
    block_ref: BlockRef,
    session: &RenderedEditSession,
    response: &Response,
) {
    if session.active == Some(block_ref) && response.clicked() {
        ui.memory_mut(|mem| {
            mem.data.insert_temp(session_active_clicked_key(ui), true);
        });
    }
}

/// Commit and close the active session block when the user clicks outside it.
///
/// Rect-based hit tests are unreliable — multiline TextEdit `response.rect` can extend
/// below the visible text and swallow clicks meant for blocks underneath. Instead we
/// track whether the active block received `response.clicked()` this frame.
pub(super) fn session_dismiss_if_clicked_outside(
    ui: &mut Ui,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
) {
    if session.active.is_none() {
        return;
    }

    if !ui.input(|i| i.pointer.any_click()) {
        return;
    }

    if ui
        .memory(|mem| mem.data.get_temp::<bool>(session_active_clicked_key(ui)))
        .unwrap_or(false)
    {
        return;
    }

    let ctx = ui.ctx().clone();
    let mut commit = |block: BlockRef, state: &rendered_session::BlockEditState| {
        commit_session_block(&ctx, block, state, source, edit_state);
    };
    session.close_active_ui(ui, CommitPolicy::SaveIfDirty, &mut commit);
}

/// Ensure a formatted block has a session buffer seeded from raw source.
///
/// Called once per render before display/edit dispatch so the buffer is always ready
/// (e.g. on first paint, after `invalidate_buffers` from a source-epoch bump).
pub(super) fn ensure_formatted_block_initialized(
    session: &mut RenderedEditSession,
    block_ref: BlockRef,
    cold_text: String,
) {
    if !session.blocks.contains_key(&block_ref) {
        session.on_text_changed(block_ref, cold_text);
        // `on_text_changed` marks dirty; this is a cold seed, not a user edit.
        if let Some(state) = session.blocks.get_mut(&block_ref) {
            state.dirty = false;
        }
    }
}

pub(super) fn render_session_formatted_edit_text(
    ui: &mut Ui,
    block_ref: BlockRef,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
    font_size: f32,
    font_family: egui::FontFamily,
    text_color: egui::Color32,
    leading: f32,
    editor_font: &EditorFont,
    strip_newlines: bool,
) -> (bool, Option<(usize, usize)>) {
    let widget_id = block_ref.widget_id(ui);

    let ctx = ui.ctx().clone();
    let mut commit_block = |block: BlockRef, state: &rendered_session::BlockEditState| {
        commit_session_block(&ctx, block, state, source, edit_state);
    };

    let font_family_clone = font_family.clone();
    let leading_for_layout = leading;
    let mut layouter = move |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
        let text = buf.as_str();
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = wrap_width;
        job.append(
            text,
            leading_for_layout,
            egui::text::TextFormat {
                font_id: FontId::new(font_size, font_family_clone.clone()),
                color: text_color,
                line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
                ..Default::default()
            },
        );
        ui.fonts_mut(|f| f.layout_job(job))
    };

    let mut output = {
        let block_state = session
            .blocks
            .get_mut(&block_ref)
            .expect("formatted block initialized above");
        if strip_newlines && block_state.text.contains('\n') {
            block_state.text = block_state.text.replace('\n', "");
        }
        TextEdit::multiline(&mut block_state.text)
            .id(widget_id)
            .font(FontId::new(font_size, font_family))
            .text_color(text_color)
            .frame(egui::Frame::NONE)
            .margin(egui::vec2(0.0, 0.0))
            .desired_width(ui.available_width())
            .desired_rows(1)
            .layouter(&mut layouter)
            .show(ui)
    };

    let response = output.response.clone();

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
        }
    }

    if response.changed() {
        let mut text = session
            .blocks
            .get(&block_ref)
            .map(|s| s.text.clone())
            .unwrap_or_default();
        if strip_newlines && text.contains('\n') {
            text = text.replace('\n', "");
        }
        session.on_text_changed(block_ref, text);
    }

    let has_focus_now = response.has_focus();
    // Lists strip newlines anyway, so any Enter exits. Paragraphs let Shift+Enter
    // insert a newline (preserved on commit) and plain Enter commits + exits.
    let enter_pressed = has_focus_now
        && ui.input(|i| i.key_pressed(Key::Enter) && (strip_newlines || !i.modifiers.shift));
    let escape_pressed = has_focus_now && ui.input(|i| i.key_pressed(Key::Escape));

    if enter_pressed {
        log::trace!(
            "session formatted: enter -> commit + display {:?}",
            block_ref
        );
        session.close_active_ui(ui, CommitPolicy::SaveIfDirty, &mut commit_block);
    } else if escape_pressed {
        log::trace!(
            "session formatted: escape -> discard + display {:?}",
            block_ref
        );
        let mut reload = |blk: BlockRef, state: &mut rendered_session::BlockEditState| {
            reload_formatted_block_from_source(blk, state, source, edit_state);
        };
        session.discard_active(&mut reload);
        // `discard_active` does not clear `active` or surrender focus.
        session.active = None;
        block_ref.surrender_focus(ui);
    } else if session.active == Some(block_ref) && response.lost_focus() {
        session.close_active_ui(ui, CommitPolicy::SaveIfDirty, &mut commit_block);
    } else if session.active != Some(block_ref) && response.has_focus() {
        // Focus arrived by Tab cycling or focus_id replay — record as active.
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

    note_session_active_clicked(ui, block_ref, session, &response);

    let _ = editor_font;

    let menu_changed = {
        let block_state = session
            .blocks
            .get_mut(&block_ref)
            .expect("formatted block initialized above");
        add_text_edit_context_menu(
            ui,
            &response,
            &mut block_state.text,
            &mut output.state.cursor,
            source.as_str(),
        )
    };
    output.state.store(ui.ctx(), widget_id);
    if menu_changed {
        let new_text = session
            .blocks
            .get(&block_ref)
            .map(|s| s.text.clone())
            .unwrap_or_default();
        session.on_text_changed(block_ref, new_text);
    }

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
}

/// Activate a formatted block from a display-area click: switch session, queue cursor.
///
/// Cursor mapping is displayed-position → raw-position so the caret lands where the
/// user clicked even though the styled display elides the raw markdown markers
/// (`**`, `_`, `` ` ``, `[…](url)`).
pub(super) fn enter_formatted_edit_on_display_click(
    ui: &mut Ui,
    block_ref: BlockRef,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
    display_rect: egui::Rect,
    displayed_plaintext: &str,
    font_size: f32,
    editor_font: &EditorFont,
    layout_wrap_width: f32,
) {
    // Bail if a link widget consumed this click first.
    let link_consumed = ui.memory(|mem| {
        mem.data
            .get_temp::<bool>(egui::Id::new("link_click_consumed_this_frame"))
            .unwrap_or(false)
    });
    if link_consumed {
        return;
    }

    let raw_text = session
        .blocks
        .get(&block_ref)
        .map(|s| s.text.clone())
        .unwrap_or_default();

    let cursor_pos = ui
        .ctx()
        .input(|i| i.pointer.interact_pos())
        .map(|click_pos| {
            let displayed_idx = compute_displayed_cursor_index(
                ui,
                displayed_plaintext,
                click_pos,
                display_rect,
                font_size,
                editor_font,
                &raw_text,
                0.0,
                layout_wrap_width,
            );
            map_displayed_to_raw(displayed_idx, &raw_text).min(raw_text.chars().count())
        });

    session_switch_to_ui(
        ui,
        session,
        block_ref,
        PendingActivation {
            cursor_char_index: cursor_pos,
            request_focus: true,
        },
        source,
        edit_state,
    );
    if let Some(state) = session.blocks.get_mut(&block_ref) {
        state.formatted_editing = true;
    }
    // The display widget that received the click is not the active block's TextEdit
    // (the TextEdit only renders next frame), so `note_session_active_clicked` is
    // never reached for it. Mark the click here so the end-of-frame
    // `session_dismiss_if_clicked_outside` does not immediately close the block we
    // just switched into edit mode.
    mark_session_active_clicked_if_clicked(ui);
    log::trace!(
        "session formatted: display click -> edit {:?} cursor={:?}",
        block_ref,
        cursor_pos
    );
}

/// Session-backed multiline TextEdit for plain paragraphs and simple list items.
pub(super) fn render_session_plain_text_block(
    ui: &mut Ui,
    block_ref: BlockRef,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
    _end_line: usize,
    cold_text: String,
    font_size: f32,
    font_family: egui::FontFamily,
    text_color: egui::Color32,
    leading: f32,
    editor_font: &EditorFont,
    strip_newlines: bool,
) -> (bool, Option<(usize, usize)>) {
    if !session.blocks.contains_key(&block_ref) {
        session.on_text_changed(block_ref, cold_text);
    }

    let widget_id = block_ref.widget_id(ui);

    let font_family_clone = font_family.clone();
    let mut layouter = move |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
        let text = buf.as_str();
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = wrap_width;
        job.append(
            text,
            leading,
            egui::text::TextFormat {
                font_id: FontId::new(font_size, font_family_clone.clone()),
                color: text_color,
                line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
                ..Default::default()
            },
        );
        ui.fonts_mut(|f| f.layout_job(job))
    };

    let mut output = {
        let block_state = session
            .blocks
            .get_mut(&block_ref)
            .expect("session block initialized above");
        if strip_newlines && block_state.text.contains('\n') {
            block_state.text = block_state.text.replace('\n', "");
        }
        TextEdit::multiline(&mut block_state.text)
            .id(widget_id)
            .font(FontId::new(font_size, font_family))
            .text_color(text_color)
            .frame(egui::Frame::NONE)
            .margin(egui::vec2(0.0, 0.0))
            .desired_width(ui.available_width())
            .desired_rows(1)
            .layouter(&mut layouter)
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
        && (response.clicked() || (response.hovered() && ui.input(|i| i.pointer.primary_pressed())))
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
        }
    }

    if response.changed() {
        let mut text = session
            .blocks
            .get(&block_ref)
            .map(|s| s.text.clone())
            .unwrap_or_default();
        if strip_newlines && text.contains('\n') {
            text = text.replace('\n', "");
        }
        session.on_text_changed(block_ref, text);
    }

    let ctx = ui.ctx().clone();
    let mut commit_block = |block: BlockRef, state: &rendered_session::BlockEditState| {
        commit_session_block(&ctx, block, state, source, edit_state);
    };

    if session.active == Some(block_ref) && response.lost_focus() {
        session.close_active_ui(ui, CommitPolicy::SaveIfDirty, &mut commit_block);
    }

    note_session_active_clicked(ui, block_ref, session, response);

    let menu_changed = {
        let block_state = session
            .blocks
            .get_mut(&block_ref)
            .expect("session block initialized above");
        add_text_edit_context_menu(
            ui,
            response,
            &mut block_state.text,
            &mut output.state.cursor,
            source.as_str(),
        )
    };
    output.state.store(ui.ctx(), widget_id);
    if menu_changed {
        let new_text = session
            .blocks
            .get(&block_ref)
            .map(|s| s.text.clone())
            .unwrap_or_default();
        session.on_text_changed(block_ref, new_text);
    }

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
}

/// Reconcile `RenderedEditSession.active` with the cell the user is interacting with.
///
/// Behaviour matrix (target cell = `BlockRef::TableCell { table_line, row, col }`):
///
/// | Previous `session.active`                      | New focused cell | Action                                              |
/// |------------------------------------------------|------------------|-----------------------------------------------------|
/// | `Some(target)` (same cell)                     | `Some(target)`   | No-op                                               |
/// | `Some(TableCell{table_line, …})` (intra-table) | `Some(other)`    | Direct assign (no commit; preserves deferred table) |
/// | `Some(other block)` or `None`                  | `Some(cell)`     | `switch_to_ui` (commits previous block via callback)|
/// | any                                            | `None`           | Leave session.active untouched; existing widget-level focus-loss + dismiss path handles commit + clear |
pub(super) fn sync_table_cell_session_active(
    ui: &mut Ui,
    table_line: usize,
    session: &mut RenderedEditSession,
    source: &mut String,
    edit_state: &mut EditState,
    output: &crate::markdown::widgets::WidgetOutput,
) {
    let Some((row, col)) = output.focused_cell else {
        return;
    };

    let target = BlockRef::TableCell {
        table_line,
        row,
        col,
    };

    if session.active == Some(target) {
        // No transition; keep dismiss flag honest so the table's own click doesn't
        // get treated as an outside click.
        mark_session_active_clicked_if_clicked(ui);
        return;
    }

    let intra_table = matches!(
        session.active,
        Some(BlockRef::TableCell {
            table_line: t,
            ..
        }) if t == table_line
    );

    if intra_table {
        // Movement between cells of the same table — do not run commit_fn for the
        // previous cell (which would set the force-commit signal and falsely flush
        // the whole table mid-navigation). Just update the active pointer.
        log::trace!(
            "session table: intra-table move {:?} -> {:?}",
            session.active,
            target
        );
        session.active = Some(target);
        mark_session_active_clicked_if_clicked(ui);
        return;
    }

    // Cross-block (or cross-table) entry into a table cell. Use switch_to_ui so the
    // previous block (heading, paragraph, …, or a cell of a different table) commits
    // through `commit_session_block`. PendingActivation::default skips focus/cursor
    // requests because EditableTable already manages cell focus.
    log::trace!(
        "session table: cross-block enter {:?} -> {:?}",
        session.active,
        target
    );
    session_switch_to_ui(
        ui,
        session,
        target,
        PendingActivation::default(),
        source,
        edit_state,
    );
    mark_session_active_clicked_if_clicked(ui);
}

/// Record that the active session block was "clicked" this frame so
/// `session_dismiss_if_clicked_outside` does not falsely dismiss while the user is
/// still interacting with the table.
pub(super) fn mark_session_active_clicked_if_clicked(ui: &mut Ui) {
    if ui.input(|i| i.pointer.any_click()) {
        let key = session_active_clicked_key(ui);
        ui.memory_mut(|mem| {
            mem.data.insert_temp(key, true);
        });
    }
}
