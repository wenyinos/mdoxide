#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::only_used_in_recursion)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::needless_range_loop)]

use super::*;

/// Clean up all rendered-editor runtime state for `tab_id` and cancel any
/// active code execution runs belonging to that tab without affecting other
/// open tabs.
pub fn cleanup_rendered_tab(tab_id: usize, ctx: &egui::Context) {
    ctx.memory_mut(|mem| {
        mem.data
            .remove::<RenderedTabRuntime>(RenderedTabRuntime::id_for_tab(tab_id));
        let editor_id = rendered_session::rendered_editor_id(tab_id);
        mem.data
            .remove::<ViewportCullingState>(editor_id.with("viewport_culling"));
        mem.data.remove::<usize>(editor_id.with(FOCUS_LINE_ID));
        mem.data.remove::<f32>(editor_id.with(TYPEWRITER_OFFSET_ID));
        mem.data.remove::<rendered_session::RenderedEditSession>(
            editor_id.with("rendered_edit_session"),
        );
    });
    crate::markdown::code_execution::cancel_for_tab(tab_id);
    log::debug!("Cleaned up rendered tab runtime for tab {}", tab_id);
}

// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
// Memory Cleanup
// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

/// Clean up temporary data stored in egui's memory for the rendered markdown editor.
///
/// This function removes all temp data entries for types used by the rendered editor's
/// interactive widgets (headings, paragraphs, lists, code blocks, tables, etc.). These
/// entries are keyed by UI hierarchy IDs combined with line numbers, and can accumulate
/// when switching between tabs or editing documents with varying numbers of elements.
///
/// Call this function when a tab is closed to free memory that would otherwise persist
/// until the application exits.
///
/// # Types Cleaned
/// - `CodeBlockData` - Code block content and edit state
/// - `MermaidBlockData` - Mermaid diagram source and render state
/// - `TableData` - Table cell contents and structure
/// - `TableEditState` - Table cell focus and navigation state
/// - `RenderedLinkState` - Link edit popup state
///
/// Headings, paragraphs, list items, and formatted variants use the per-tab
/// `RenderedEditSession` and are cleared when the editor's egui id is dropped.
///
/// # Note
/// This performs a blanket cleanup of ALL entries for these types. When multiple tabs
/// are open, this will also clear temp data for the remaining tabs. This is acceptable
/// because:
/// 1. These are temporary edit buffers - content is preserved in the document source
/// 2. The data is lazily recreated when widgets are rendered
/// 3. At most one tab is typically being actively edited
///
/// # Example
/// ```ignore
/// // In tab close handler:
/// self.state.close_tab(index);
/// cleanup_rendered_editor_memory(ctx);
/// ```
pub fn cleanup_rendered_editor_memory(_ctx: &egui::Context) {
    // Global `remove_by_type` was removed because it evicted live state from
    // other open tabs. Per-tab cleanup now happens in `cleanup_rendered_tab(tab_id, ctx)`.
    log::debug!(
        "cleanup_rendered_editor_memory called (use cleanup_rendered_tab for per-tab cleanup)"
    );
}
