//! Editable markdown table widget and state.

use super::inline_parser::{
    cell_contains_math, math_cell_raw_cursor_at_click, measure_math_cell, paint_math_cell,
    serialize_inline_content, table_cell_layout_job, table_cell_raw_cursor_at_click,
};
use super::{WidgetColors, WidgetOutput};
use crate::config::{EditorFont, Theme};
use crate::markdown::parser::{MarkdownNode, MarkdownNodeType};
use crate::ui::phosphor_icons::{
    phosphor_rich_text, TEXT_ALIGN_CENTER, TEXT_ALIGN_LEFT, TEXT_ALIGN_RIGHT,
};
use eframe::egui::{self, FontId, Key, RichText, TextEdit, Ui};
use rust_i18n::t;

// ─────────────────────────────────────────────────────────────────────────────
// Editable Table Widget
// ─────────────────────────────────────────────────────────────────────────────

/// Shared across all [`EditableTable`] instances in one frame / document view.
#[derive(Debug, Clone, Default)]
struct TableGlobalFocus {
    /// Table that had a focused cell on the previous frame.
    active_table: Option<egui::Id>,
    active_cell: Option<(usize, usize)>,
    /// Cell the user clicked (may belong to a different table; set during layout).
    pending_cell: Option<(egui::Id, usize, usize)>,
}

fn table_global_focus_id() -> egui::Id {
    egui::Id::new("mdoxide_table_global_focus")
}

/// Force-commit signal egui id for the table starting at `table_line`.
///
/// Written by [`RenderedEditSession`] commit callbacks when the session switches away
/// from a [`BlockRef::TableCell`](crate::markdown::rendered_session::BlockRef::TableCell);
/// read by [`EditableTable::show`] on its next frame.
fn table_force_commit_id(tab_id: usize, table_line: usize) -> egui::Id {
    egui::Id::new(("mdoxide_table_force_commit", tab_id, table_line))
}

/// Request that the next render of the table starting at `table_line` in `tab_id`
/// commit dirty edits to source immediately (regardless of focus state).
///
/// Used by `RenderedEditSession` when switching from a table cell to a non-table block,
/// so the table writes back without waiting for the existing focus-loss defer cycle.
pub fn signal_table_force_commit(ctx: &egui::Context, tab_id: usize, table_line: usize) {
    ctx.data_mut(|d| d.insert_temp(table_force_commit_id(tab_id, table_line), true));
}

/// Consume the force-commit signal for `(tab_id, table_line)` (one-shot).
fn take_table_force_commit(ui: &mut Ui, tab_id: usize, table_line: usize) -> bool {
    let id = table_force_commit_id(tab_id, table_line);
    let v = ui.memory(|m| m.data.get_temp::<bool>(id)).unwrap_or(false);
    if v {
        ui.memory_mut(|m| m.data.remove::<bool>(id));
    }
    v
}

fn load_table_global_focus(ui: &Ui) -> TableGlobalFocus {
    ui.memory(|mem| {
        mem.data
            .get_temp::<TableGlobalFocus>(table_global_focus_id())
            .unwrap_or_default()
    })
}

fn save_table_global_focus(ui: &mut Ui, global: TableGlobalFocus) {
    ui.memory_mut(|mem| {
        mem.data.insert_temp(table_global_focus_id(), global);
    });
}

#[allow(clippy::too_many_arguments)]
fn request_table_cell_focus(
    edit_state: &mut TableEditState,
    global: &mut TableGlobalFocus,
    ui: &mut Ui,
    table_id: egui::Id,
    _table_line: usize,
    row: usize,
    col: usize,
    cursor_char: Option<usize>,
) {
    if let Some((fr, fc)) = edit_state.focused_cell {
        if fr != row || fc != col {
            let prev_cell_id = table_id.with("cell").with(fr).with(fc);
            ui.memory_mut(|m| m.surrender_focus(prev_cell_id));
        }
    }
    if let Some(active_table) = global.active_table {
        if active_table != table_id {
            if let Some((fr, fc)) = global.active_cell {
                let prev_cell_id = active_table.with("cell").with(fr).with(fc);
                ui.memory_mut(|m| m.surrender_focus(prev_cell_id));
            }
        }
    }
    let cell_id = table_id.with("cell").with(row).with(col);
    ui.memory_mut(|m| m.request_focus(cell_id));
    edit_state.pending_focus = Some((row, col));
    edit_state.pending_cursor_char = cursor_char;
    global.pending_cell = Some((table_id, row, col));
}

/// State for tracking table cell editing and navigation.
#[derive(Debug, Clone, Default)]
pub struct TableEditState {
    /// Currently focused cell (row, column). None if no cell is focused.
    pub focused_cell: Option<(usize, usize)>,
    /// Cell that should receive focus on the next frame.
    pub pending_focus: Option<(usize, usize)>,
    /// Caret index in raw cell text when entering edit mode from a display click.
    pub pending_cursor_char: Option<usize>,
    /// Whether any cell had focus in the previous frame.
    /// Used to detect when focus leaves the table entirely.
    pub had_focus_last_frame: bool,
    /// Whether any cell content was modified while editing.
    /// Reset when focus leaves the table.
    pub content_modified: bool,
    /// Buffer edits until focus has fully left (see `defer_commit_age`).
    defer_commit: bool,
    /// Frames since `defer_commit` began; commit only after >= 2 so tables lower in
    /// the document can record `TableGlobalFocus::pending_cell` first.
    defer_commit_age: u8,
    /// User-resized column widths. None = use auto-calculated widths.
    /// Stored as absolute pixels; normalized to table_width on each frame.
    pub custom_col_widths: Option<Vec<f32>>,
}

impl TableEditState {
    /// Create a new table edit state with no focused cell.
    pub fn new() -> Self {
        Self::default()
    }

    /// Request focus on a specific cell.
    pub fn focus_cell(&mut self, row: usize, col: usize) {
        self.pending_focus = Some((row, col));
        self.pending_cursor_char = None;
    }

    /// Clear focus from all cells.
    pub fn clear_focus(&mut self) {
        self.focused_cell = None;
        self.pending_focus = None;
        self.pending_cursor_char = None;
    }

    /// Move to the next cell (right, then down to next row).
    pub fn move_next(&mut self, num_rows: usize, num_cols: usize) {
        if let Some((row, col)) = self.focused_cell {
            self.pending_cursor_char = None;
            if col + 1 < num_cols {
                // Move right
                self.pending_focus = Some((row, col + 1));
            } else if row + 1 < num_rows {
                // Move to first cell of next row
                self.pending_focus = Some((row + 1, 0));
            }
            // If at last cell, stay there
        }
    }

    /// Move to the previous cell (left, then up to previous row).
    pub fn move_prev(&mut self, num_cols: usize) {
        if let Some((row, col)) = self.focused_cell {
            self.pending_cursor_char = None;
            if col > 0 {
                // Move left
                self.pending_focus = Some((row, col - 1));
            } else if row > 0 {
                // Move to last cell of previous row
                self.pending_focus = Some((row - 1, num_cols - 1));
            }
            // If at first cell, stay there
        }
    }

    /// Move to the cell in the next row (same column).
    pub fn move_down(&mut self, num_rows: usize) {
        if let Some((row, col)) = self.focused_cell {
            self.pending_cursor_char = None;
            if row + 1 < num_rows {
                self.pending_focus = Some((row + 1, col));
            }
            // If at last row, stay there
        }
    }

    /// Move to the cell in the previous row (same column).
    pub fn move_up(&mut self) {
        if let Some((row, col)) = self.focused_cell {
            self.pending_cursor_char = None;
            if row > 0 {
                self.pending_focus = Some((row - 1, col));
            }
            // If at first row, stay there
        }
    }
}

/// State for an editable table cell.
#[derive(Debug, Clone)]
pub struct TableCellData {
    /// The text content of the cell
    pub text: String,
}

impl TableCellData {
    /// Create a new table cell with the given text.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

/// State for an editable table.
#[derive(Debug, Clone)]
pub struct TableData {
    /// Table rows (first row is the header)
    pub rows: Vec<Vec<TableCellData>>,
    /// Column alignments
    pub alignments: Vec<crate::markdown::parser::TableAlignment>,
    /// Number of columns
    pub num_columns: usize,
}

impl TableData {
    /// Create a new empty table with the given dimensions.
    pub fn new(num_columns: usize, num_rows: usize) -> Self {
        let alignments = vec![crate::markdown::parser::TableAlignment::None; num_columns];
        let rows = (0..num_rows)
            .map(|_| (0..num_columns).map(|_| TableCellData::new("")).collect())
            .collect();

        Self {
            rows,
            alignments,
            num_columns,
        }
    }

    /// Create table data from a markdown table node.
    pub fn from_node(node: &MarkdownNode) -> Self {
        use crate::markdown::parser::TableAlignment;

        // Extract alignments and num_columns from the table node
        let (alignments, num_columns) = match &node.node_type {
            MarkdownNodeType::Table {
                alignments,
                num_columns,
            } => (alignments.clone(), *num_columns),
            _ => (Vec::new(), 0),
        };

        // Extract rows from children
        let rows: Vec<Vec<TableCellData>> = node
            .children
            .iter()
            .filter_map(|row_node| {
                if let MarkdownNodeType::TableRow { .. } = &row_node.node_type {
                    let cells: Vec<TableCellData> = row_node
                        .children
                        .iter()
                        .map(|cell| TableCellData::new(serialize_inline_content(cell)))
                        .collect();
                    Some(cells)
                } else {
                    None
                }
            })
            .collect();

        // Ensure alignments match column count
        let alignments = if alignments.len() < num_columns {
            let mut a = alignments;
            a.resize(num_columns, TableAlignment::None);
            a
        } else {
            alignments
        };

        Self {
            rows,
            alignments,
            num_columns,
        }
    }

    /// Add a new row at the end of the table.
    pub fn add_row(&mut self) {
        let new_row = (0..self.num_columns)
            .map(|_| TableCellData::new(""))
            .collect();
        self.rows.push(new_row);
    }

    /// Insert a new row at the specified index.
    pub fn insert_row(&mut self, index: usize) {
        let new_row = (0..self.num_columns)
            .map(|_| TableCellData::new(""))
            .collect();
        if index <= self.rows.len() {
            self.rows.insert(index, new_row);
        }
    }

    /// Remove a row at the specified index.
    /// Cannot remove the header row (index 0) if it's the only row.
    pub fn remove_row(&mut self, index: usize) {
        if self.rows.len() > 1 && index < self.rows.len() {
            self.rows.remove(index);
        }
    }

    /// Add a new column at the end of the table.
    pub fn add_column(&mut self) {
        use crate::markdown::parser::TableAlignment;

        self.num_columns += 1;
        self.alignments.push(TableAlignment::None);
        for row in &mut self.rows {
            row.push(TableCellData::new(""));
        }
    }

    /// Insert a new column at the specified index.
    pub fn insert_column(&mut self, index: usize) {
        use crate::markdown::parser::TableAlignment;

        if index <= self.num_columns {
            self.num_columns += 1;
            self.alignments.insert(index, TableAlignment::None);
            for row in &mut self.rows {
                row.insert(index, TableCellData::new(""));
            }
        }
    }

    /// Remove a column at the specified index.
    /// Cannot remove if it's the only column.
    pub fn remove_column(&mut self, index: usize) {
        if self.num_columns > 1 && index < self.num_columns {
            self.num_columns -= 1;
            if index < self.alignments.len() {
                self.alignments.remove(index);
            }
            for row in &mut self.rows {
                if index < row.len() {
                    row.remove(index);
                }
            }
        }
    }

    /// Set the alignment for a column.
    pub fn set_column_alignment(
        &mut self,
        column: usize,
        alignment: crate::markdown::parser::TableAlignment,
    ) {
        if column < self.alignments.len() {
            self.alignments[column] = alignment;
        }
    }

    /// Cycle to the next alignment for a column.
    pub fn cycle_column_alignment(&mut self, column: usize) {
        use crate::markdown::parser::TableAlignment;

        if column < self.alignments.len() {
            self.alignments[column] = match self.alignments[column] {
                TableAlignment::None => TableAlignment::Left,
                TableAlignment::Left => TableAlignment::Center,
                TableAlignment::Center => TableAlignment::Right,
                TableAlignment::Right => TableAlignment::None,
            };
        }
    }

    /// Generate the markdown table syntax.
    pub fn to_markdown(&self) -> String {
        use crate::markdown::parser::TableAlignment;

        if self.rows.is_empty() || self.num_columns == 0 {
            return String::new();
        }

        let mut output = String::new();

        // Calculate column widths for better formatting
        let mut col_widths: Vec<usize> = vec![3; self.num_columns];
        for row in &self.rows {
            for (i, cell) in row.iter().enumerate() {
                if i < col_widths.len() {
                    col_widths[i] = col_widths[i].max(cell.text.len());
                }
            }
        }

        // Header row
        if !self.rows.is_empty() {
            output.push('|');
            for (i, cell) in self.rows[0].iter().enumerate() {
                let width = col_widths.get(i).copied().unwrap_or(3);
                output.push(' ');
                output.push_str(&format!("{:width$}", cell.text, width = width));
                output.push_str(" |");
            }
            output.push('\n');
        }

        // Separator row with alignment
        output.push('|');
        for i in 0..self.num_columns {
            let align = self
                .alignments
                .get(i)
                .copied()
                .unwrap_or(TableAlignment::None);
            let width = col_widths.get(i).copied().unwrap_or(3);
            let sep = match align {
                TableAlignment::Left => format!(":{}", "-".repeat(width.max(3) - 1)),
                TableAlignment::Center => {
                    format!(":{}:", "-".repeat(width.max(3).saturating_sub(2)))
                }
                TableAlignment::Right => format!("{}:", "-".repeat(width.max(3) - 1)),
                TableAlignment::None => "-".repeat(width.max(3)),
            };
            output.push_str(&sep);
            output.push('|');
        }
        output.push('\n');

        // Data rows
        for row in self.rows.iter().skip(1) {
            output.push('|');
            for (i, cell) in row.iter().enumerate() {
                let width = col_widths.get(i).copied().unwrap_or(3);
                output.push(' ');
                output.push_str(&format!("{:width$}", cell.text, width = width));
                output.push_str(" |");
            }
            output.push('\n');
        }

        // Remove trailing newline
        if output.ends_with('\n') {
            output.pop();
        }

        output
    }

    /// Check if the table has a header row.
    pub fn has_header(&self) -> bool {
        !self.rows.is_empty()
    }

    /// Get the number of rows (including header).
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }
}

/// An editable table widget that syncs to markdown.
///
/// This widget renders a markdown table with:
/// - Editable cells using `TextEdit`
/// - Add/remove row and column buttons
/// - Column alignment controls
/// - Automatic markdown regeneration
///
/// # Example
///
/// ```ignore
/// let mut table_data = TableData::from_node(&table_node);
///
/// let output = EditableTable::new(&mut table_data)
///     .font_size(14.0)
///     .show(ui);
///
/// if output.changed {
///     // output.markdown contains the regenerated table
/// }
/// ```
pub struct EditableTable<'a> {
    /// The table data
    data: &'a mut TableData,
    /// Font size for cells
    font_size: f32,
    /// Colors for styling
    colors: Option<WidgetColors>,
    /// Whether to show add/remove controls
    show_controls: bool,
    /// Whether to show alignment controls
    show_alignment_controls: bool,
    /// Unique ID for the table
    id: Option<egui::Id>,
    /// Source line number (for stable cross-widget focus).
    source_line: Option<usize>,
    /// Hard maximum width for the table (overrides available_width)
    max_width: Option<f32>,
    /// Editor font for styled text rendering (bold/italic variants)
    editor_font: Option<EditorFont>,
    /// Owning tab ID for per-tab signal isolation.
    tab_id: usize,
}

/// Height to reserve for a painted cell galley, including ink below the
/// logical box (CJK glyphs and italics can overflow `galley.rect`).
fn table_cell_galley_height(galley: &egui::Galley) -> f32 {
    let logical = galley.size().y.max(0.0);
    let mesh = galley.mesh_bounds;
    if !mesh.min.y.is_finite() || !mesh.max.y.is_finite() || mesh.max.y < mesh.min.y {
        return logical;
    }
    logical + (mesh.max.y - galley.rect.max.y).max(0.0)
}

impl<'a> EditableTable<'a> {
    /// Create a new editable table widget.
    pub fn new(data: &'a mut TableData) -> Self {
        Self {
            data,
            font_size: 14.0,
            colors: None,
            show_controls: true,
            show_alignment_controls: true,
            id: None,
            source_line: None,
            max_width: None,
            editor_font: None,
            tab_id: 0,
        }
    }

    /// Set the owning tab ID for per-tab signal isolation.
    #[must_use]
    pub fn tab_id(mut self, tab_id: usize) -> Self {
        self.tab_id = tab_id;
        self
    }

    /// Set the font size.
    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = size;
        self
    }

    /// Set the widget colors.
    #[must_use]
    pub fn colors(mut self, colors: WidgetColors) -> Self {
        self.colors = Some(colors);
        self
    }

    /// Enable or disable add/remove controls.
    #[must_use]
    pub fn with_controls(mut self, enabled: bool) -> Self {
        self.show_controls = enabled;
        self
    }

    /// Enable or disable alignment controls (currently disabled/not implemented).
    #[must_use]
    #[allow(dead_code)]
    pub fn with_alignment_controls(mut self, _enabled: bool) -> Self {
        // Alignment controls are disabled for now
        self.show_alignment_controls = false;
        self
    }

    /// Set a custom ID for the table.
    #[must_use]
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Set the markdown source line for this table (used for focus switching).
    #[must_use]
    pub fn source_line(mut self, line: usize) -> Self {
        self.source_line = Some(line);
        self
    }

    /// Set a hard maximum width for the table.
    #[must_use]
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = Some(width);
        self
    }

    /// Set the editor font for styled text rendering in non-editing cells.
    #[must_use]
    pub fn editor_font(mut self, font: EditorFont) -> Self {
        self.editor_font = Some(font);
        self
    }

    /// Show the table widget and return the output.
    pub fn show(self, ui: &mut Ui) -> WidgetOutput {
        use crate::markdown::parser::TableAlignment;

        let colors = self
            .colors
            .unwrap_or_else(|| WidgetColors::resolved(ui, Theme::System));

        let table_id = self.id.unwrap_or_else(|| ui.id().with("editable_table"));
        let table_line = self.source_line.unwrap_or(0);

        // Get or create the table edit state
        let mut edit_state: TableEditState = ui.memory_mut(|mem| {
            mem.data
                .get_temp_mut_or_insert_with(table_id.with("edit_state"), TableEditState::new)
                .clone()
        });

        let mut global = load_table_global_focus(ui);

        // Track if we should signal a change to the source
        let mut changed = false;

        // External (session-driven) force-commit: e.g. user switched from this cell to a
        // heading; the session's commit callback wrote a one-shot flag for this table.
        // Honor it by treating the existing buffered edits as committable on this frame.
        let force_commit_requested = take_table_force_commit(ui, self.tab_id, table_line);

        // Cross-table pending focus from a table rendered earlier this frame.
        if let Some((tid, row, col)) = global.pending_cell {
            if tid == table_id && edit_state.pending_focus.is_none() {
                edit_state.pending_focus = Some((row, col));
                edit_state.pending_cursor_char = None;
                global.pending_cell = None;
            }
        }

        // Track if any cell has focus this frame
        let mut any_cell_has_focus = false;

        // Track actions to perform after iteration (to avoid borrow issues)
        let mut action: Option<TableAction> = None;

        // Track which cell to request focus on
        let pending_focus = edit_state.pending_focus.take();

        // Determine dark mode for styling
        let is_dark = colors.text.r() > 128;

        // Table styling colors - modern, subtle palette
        let header_bg = if is_dark {
            egui::Color32::from_rgb(40, 44, 52)
        } else {
            egui::Color32::from_rgb(248, 249, 250)
        };

        let cell_bg = if is_dark {
            egui::Color32::from_rgb(30, 33, 40)
        } else {
            egui::Color32::from_rgb(255, 255, 255)
        };

        let border_color = if is_dark {
            egui::Color32::from_rgb(55, 60, 70)
        } else {
            egui::Color32::from_rgb(222, 226, 230)
        };

        let hover_bg = if is_dark {
            egui::Color32::from_rgb(50, 55, 65)
        } else {
            egui::Color32::from_rgb(240, 242, 245)
        };

        let control_color = if is_dark {
            egui::Color32::from_rgb(140, 145, 155)
        } else {
            egui::Color32::from_rgb(130, 135, 145)
        };

        let control_hover_color = if is_dark {
            egui::Color32::from_rgb(200, 205, 215)
        } else {
            egui::Color32::from_rgb(80, 85, 95)
        };

        ui.add_space(4.0);

        let num_cols = self.data.num_columns.max(1);
        let min_col_width = 40.0_f32;
        let _char_width = self.font_size * 0.6;
        let cell_h_pad = 10.0_f32;
        let cell_v_pad = 8.0_f32;
        let line_height = self.font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR;

        // Use the explicit max_width if provided, otherwise fall back to available
        let frame_h_margin = 4.0 * 2.0;
        let hard_width = self
            .max_width
            .unwrap_or_else(|| ui.available_width())
            .min(ui.available_width());
        let table_width = (hard_width - frame_h_margin).max(min_col_width);

        // Measurement and painting must use the same font/styling job; otherwise
        // bold headers and inline code measure narrower than they paint.
        let cell_editor_font = self.editor_font.clone().unwrap_or(EditorFont::Inter);

        // Column widths: short columns keep their natural width,
        // remaining space is distributed among long columns.
        let col_widths: Vec<f32> = {
            // Measure each column's single-line natural width
            let natural: Vec<f32> = (0..num_cols)
                .map(|ci| {
                    let max_text_w = self
                        .data
                        .rows
                        .iter()
                        .enumerate()
                        .filter_map(|(ri, r)| r.get(ci).map(|c| (ri, c)))
                        .map(|(ri, c)| {
                            if cell_contains_math(&c.text) {
                                let (w, _) = measure_math_cell(
                                    ui,
                                    &c.text,
                                    self.font_size,
                                    &cell_editor_font,
                                    egui::Color32::PLACEHOLDER,
                                    colors.code_bg,
                                    f32::INFINITY,
                                    ri == 0,
                                );
                                return w;
                            }
                            let job = table_cell_layout_job(
                                &c.text,
                                self.font_size,
                                &cell_editor_font,
                                egui::Color32::PLACEHOLDER,
                                colors.code_bg,
                                f32::INFINITY,
                                ri == 0,
                            );
                            let galley = ui.fonts_mut(|f| f.layout_job(job));
                            galley.size().x
                        })
                        .fold(0.0_f32, f32::max);
                    (max_text_w + cell_h_pad * 2.0).max(min_col_width)
                })
                .collect();

            let total_natural: f32 = natural.iter().sum();

            if total_natural <= table_width {
                // Everything fits on one line — scale up proportionally
                let scale = table_width / total_natural;
                natural.iter().map(|&w| w * scale).collect()
            } else {
                // Some columns must wrap. Give short columns their natural
                // width; distribute the remainder among long columns.
                let fair_share = table_width / num_cols as f32;

                // "Short" = fits in fair_share or less
                let mut short_total = 0.0_f32;
                let mut long_natural_total = 0.0_f32;
                let mut is_short = vec![false; num_cols];

                for (ci, &nw) in natural.iter().enumerate() {
                    if nw <= fair_share {
                        is_short[ci] = true;
                        short_total += nw;
                    } else {
                        long_natural_total += nw;
                    }
                }

                let remaining = (table_width - short_total).max(0.0);

                natural
                    .iter()
                    .enumerate()
                    .map(|(ci, &nw)| {
                        if is_short[ci] {
                            nw
                        } else if long_natural_total > 0.0 {
                            (nw / long_natural_total * remaining).max(min_col_width)
                        } else {
                            remaining / num_cols as f32
                        }
                    })
                    .collect()
            }
        };

        // Apply user-resized column widths if available, scaled to current table_width
        let mut col_widths = if let Some(ref custom) = edit_state.custom_col_widths {
            if custom.len() == num_cols {
                let sum: f32 = custom.iter().sum();
                if sum > 0.0 {
                    custom.iter().map(|&w| w * table_width / sum).collect()
                } else {
                    col_widths
                }
            } else {
                col_widths
            }
        } else {
            col_widths
        };

        // Per-column minimums can push the sum past the frame width, which clips
        // the last column. Scale the whole row back so it always fits.
        let col_sum: f32 = col_widths.iter().sum();
        if col_sum > table_width + 0.5 {
            let scale = table_width / col_sum;
            for width in &mut col_widths {
                *width *= scale;
            }
        }

        // Pre-measure row heights at the exact column widths using the same
        // styled galleys that are painted below (including 1.6x line height).
        let row_heights: Vec<f32> = (0..self.data.rows.len())
            .map(|ri| {
                let mut max_h = line_height;
                if let Some(row) = self.data.rows.get(ri) {
                    for ci in 0..num_cols {
                        if let Some(cell) = row.get(ci) {
                            let cw = col_widths.get(ci).copied().unwrap_or(100.0);
                            let wrap_w = (cw - cell_h_pad * 2.0).max(20.0);
                            if cell_contains_math(&cell.text) {
                                let (_, h) = measure_math_cell(
                                    ui,
                                    &cell.text,
                                    self.font_size,
                                    &cell_editor_font,
                                    egui::Color32::PLACEHOLDER,
                                    colors.code_bg,
                                    wrap_w,
                                    ri == 0,
                                );
                                max_h = max_h.max(h);
                                continue;
                            }
                            let job = table_cell_layout_job(
                                &cell.text,
                                self.font_size,
                                &cell_editor_font,
                                egui::Color32::PLACEHOLDER,
                                colors.code_bg,
                                wrap_w,
                                ri == 0,
                            );
                            let galley = ui.fonts_mut(|f| f.layout_job(job));
                            max_h = max_h.max(table_cell_galley_height(&galley));
                        }
                    }
                }
                max_h + cell_v_pad * 2.0 + 2.0
            })
            .collect();

        let stripe_color = if is_dark {
            egui::Color32::from_rgb(35, 38, 46)
        } else {
            egui::Color32::from_rgb(245, 247, 250)
        };

        // Display-cell hit targets (filled during layout; used after for focus switching).
        let mut cell_click_targets: Vec<((usize, usize), egui::Rect)> = Vec::new();

        // Main table frame
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, border_color))
            .inner_margin(egui::Margin::symmetric(4, 0))
            .corner_radius(6)
            .shadow(if is_dark {
                egui::epaint::Shadow::NONE
            } else {
                egui::epaint::Shadow {
                    offset: [0, 1],
                    blur: 3,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(8),
                }
            })
            .show(ui, |ui| {
                ui.set_min_width(table_width);
                ui.set_max_width(table_width);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

                let frame_left = ui.cursor().min.x;
                let mut table_top_y = 0.0_f32;
                let mut table_bottom_y = 0.0_f32;

                for row_idx in 0..self.data.rows.len() {
                    let is_header = row_idx == 0;
                    let row_h = row_heights
                        .get(row_idx)
                        .copied()
                        .unwrap_or(line_height + cell_v_pad * 2.0);

                    // Reserve a paint slot for the background (filled after we know actual height)
                    let bg_idx = ui.painter().add(egui::Shape::Noop);

                    let row_response = ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        // Force the row to be exactly table_width wide
                        ui.set_min_width(table_width);
                        ui.set_max_width(table_width);

                        for col_idx in 0..num_cols {
                            let cw = col_widths
                                .get(col_idx)
                                .copied()
                                .unwrap_or(table_width / num_cols as f32);

                            let text_color = if is_header {
                                colors.heading
                            } else {
                                colors.text
                            };

                            let cell_size = egui::vec2(cw, row_h);
                            ui.allocate_ui_with_layout(
                                cell_size,
                                egui::Layout::top_down(egui::Align::LEFT),
                                |ui| {
                                    ui.set_min_width(cw);
                                    ui.set_max_width(cw);

                                    ui.add_space(cell_v_pad);
                                    ui.horizontal(|ui| {
                                        ui.add_space(cell_h_pad);
                                        let inner_w = (cw - cell_h_pad * 2.0).max(20.0);

                                        if let Some(row) = self.data.rows.get_mut(row_idx) {
                                            if let Some(cell) = row.get_mut(col_idx) {
                                                let cell_id = table_id
                                                    .with("cell")
                                                    .with(row_idx)
                                                    .with(col_idx);
                                                let font = FontId::proportional(self.font_size);

                                                let cell_has_focus =
                                                    ui.memory(|mem| mem.has_focus(cell_id));
                                                let wants_focus =
                                                    pending_focus == Some((row_idx, col_idx));

                                                if cell_has_focus || wants_focus {
                                                    // EDITING MODE: show raw TextEdit
                                                    // Consume Shift+Tab before plain Tab — egui
                                                    // treats Modifiers::NONE as matching Shift+Tab too
                                                    // (`matches_logically`).
                                                    let shift_tab_pressed = cell_has_focus
                                                        && ui.input_mut(|i| {
                                                            i.consume_key(
                                                                egui::Modifiers::SHIFT,
                                                                Key::Tab,
                                                            )
                                                        });
                                                    let tab_pressed = cell_has_focus
                                                        && ui.input_mut(|i| {
                                                            i.consume_key(
                                                                egui::Modifiers::NONE,
                                                                Key::Tab,
                                                            )
                                                        });
                                                    let enter_pressed = cell_has_focus
                                                        && ui.input_mut(|i| {
                                                            i.consume_key(
                                                                egui::Modifiers::NONE,
                                                                Key::Enter,
                                                            )
                                                        });

                                                    let wrap_font = font.clone();
                                                    let wrap_color = text_color;
                                                    let mut layouter =
                                                        move |ui_inner: &egui::Ui,
                                                              buf: &dyn egui::TextBuffer,
                                                              _wrap_width: f32| {
                                                            let text = buf.as_str();
                                                            let job =
                                                                egui::text::LayoutJob::simple(
                                                                    text.to_string(),
                                                                    wrap_font.clone(),
                                                                    wrap_color,
                                                                    inner_w,
                                                                );
                                                            ui_inner
                                                                .fonts_mut(|f| f.layout_job(job))
                                                        };

                                                    let mut output =
                                                        TextEdit::multiline(&mut cell.text)
                                                            .id(cell_id)
                                                            .font(font)
                                                            .text_color(text_color)
                                                            .frame(egui::Frame::NONE)
                                                            .desired_width(inner_w)
                                                            .desired_rows(1)
                                                            // Default TextEdit steals Tab focus to egui tab order;
                                                            // stay in-tab and handle Tab→next cell ourselves.
                                                            .lock_focus(true)
                                                            .layouter(&mut layouter)
                                                            .show(ui);

                                                    if cell.text.contains('\n') {
                                                        cell.text = cell.text.replace('\n', " ");
                                                        edit_state.content_modified = true;
                                                    }

                                                    let response = output.response;
                                                    if wants_focus {
                                                        response.request_focus();
                                                        if let Some(pos) =
                                                            edit_state.pending_cursor_char.take()
                                                        {
                                                            let ccursor =
                                                                egui::text::CCursor::new(pos);
                                                            output.state.cursor.set_char_range(
                                                                Some(
                                                                    egui::text::CCursorRange::one(
                                                                        ccursor,
                                                                    ),
                                                                ),
                                                            );
                                                            output.state.store(ui.ctx(), cell_id);
                                                        }
                                                    }
                                                    if response.has_focus() {
                                                        edit_state.focused_cell =
                                                            Some((row_idx, col_idx));
                                                        any_cell_has_focus = true;
                                                        let nr = self.data.rows.len();
                                                        let nc = self.data.num_columns;
                                                        if shift_tab_pressed {
                                                            edit_state.move_prev(nc);
                                                        } else if tab_pressed {
                                                            edit_state.move_next(nr, nc);
                                                        } else if enter_pressed {
                                                            edit_state.move_down(nr);
                                                        } else if ui
                                                            .input(|i| i.key_pressed(Key::Escape))
                                                        {
                                                            edit_state.clear_focus();
                                                            ui.memory_mut(|m| {
                                                                m.surrender_focus(cell_id)
                                                            });
                                                        }
                                                    }
                                                    if response.changed() {
                                                        edit_state.content_modified = true;
                                                    }
                                                } else {
                                                    // DISPLAY MODE: show rich text with inline formatting
                                                    let display_bold = is_header;
                                                    let inner_h =
                                                        (row_h - cell_v_pad * 2.0).max(line_height);
                                                    let (_, response) = ui.allocate_exact_size(
                                                        egui::vec2(inner_w, inner_h),
                                                        egui::Sense::click(),
                                                    );
                                                    cell_click_targets
                                                        .push(((row_idx, col_idx), response.rect));
                                                    if cell_contains_math(&cell.text) {
                                                        paint_math_cell(
                                                            ui,
                                                            response.rect,
                                                            &cell.text,
                                                            self.font_size,
                                                            &cell_editor_font,
                                                            text_color,
                                                            colors.code_bg,
                                                            inner_w,
                                                            display_bold,
                                                        );
                                                    } else {
                                                        let job = table_cell_layout_job(
                                                            &cell.text,
                                                            self.font_size,
                                                            &cell_editor_font,
                                                            text_color,
                                                            colors.code_bg,
                                                            inner_w,
                                                            display_bold,
                                                        );
                                                        let galley =
                                                            ui.fonts_mut(|f| f.layout_job(job));
                                                        ui.painter().galley(
                                                            response.rect.min,
                                                            galley,
                                                            text_color,
                                                        );
                                                    }

                                                    // When a TextEdit already has focus, egui often
                                                    // uses the first click only to defocus it;
                                                    // `clicked()` may not fire on the target cell.
                                                    // `primary_pressed()` on hover catches that case.
                                                    let switching_from_other = edit_state
                                                        .focused_cell
                                                        .is_some_and(|(fr, fc)| {
                                                            fr != row_idx || fc != col_idx
                                                        })
                                                        || global
                                                            .active_table
                                                            .is_some_and(|t| t != table_id);
                                                    let activate_cell = response.clicked()
                                                        || response.double_clicked()
                                                        || (switching_from_other
                                                            && response.hovered()
                                                            && ui.input(|i| {
                                                                i.pointer.primary_pressed()
                                                            }));
                                                    if activate_cell {
                                                        let cursor_char = ui
                                                            .ctx()
                                                            .input(|i| i.pointer.interact_pos())
                                                            .map(|click_pos| {
                                                                if cell_contains_math(&cell.text) {
                                                                    math_cell_raw_cursor_at_click(
                                                                        ui,
                                                                        click_pos,
                                                                        response.rect,
                                                                        &cell.text,
                                                                        self.font_size,
                                                                        &cell_editor_font,
                                                                        inner_w,
                                                                        display_bold,
                                                                    )
                                                                } else {
                                                                    table_cell_raw_cursor_at_click(
                                                                        ui,
                                                                        click_pos,
                                                                        response.rect,
                                                                        &cell.text,
                                                                        self.font_size,
                                                                        &cell_editor_font,
                                                                        text_color,
                                                                        colors.code_bg,
                                                                        inner_w,
                                                                        display_bold,
                                                                    )
                                                                }
                                                            });
                                                        request_table_cell_focus(
                                                            &mut edit_state,
                                                            &mut global,
                                                            ui,
                                                            table_id,
                                                            table_line,
                                                            row_idx,
                                                            col_idx,
                                                            cursor_char,
                                                        );
                                                    }
                                                    if response.hovered() {
                                                        ui.ctx().set_cursor_icon(
                                                            egui::CursorIcon::Text,
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    });
                                },
                            );
                        }
                    });

                    // Track table vertical extent for resize handles
                    let actual_rect = row_response.response.rect;
                    if row_idx == 0 {
                        table_top_y = actual_rect.min.y;
                    }
                    table_bottom_y = actual_rect.max.y;

                    // Paint row background into reserved slot using actual rendered dimensions
                    let bg_rect = egui::Rect::from_min_size(
                        egui::pos2(frame_left, actual_rect.min.y),
                        egui::vec2(table_width, actual_rect.height()),
                    );
                    let bg_color = if is_header {
                        header_bg
                    } else if row_idx % 2 == 0 {
                        stripe_color
                    } else {
                        cell_bg
                    };
                    ui.painter()
                        .set(bg_idx, egui::Shape::rect_filled(bg_rect, 0.0, bg_color));
                    let row_y_min = actual_rect.min.y;
                    let row_y_max = actual_rect.max.y;

                    // Vertical column separators
                    {
                        let mut x = frame_left;
                        for ci in 0..num_cols - 1 {
                            x += col_widths.get(ci).copied().unwrap_or(0.0);
                            ui.painter().vline(
                                x,
                                row_y_min..=row_y_max,
                                egui::Stroke::new(0.5, border_color),
                            );
                        }
                    }

                    // Horizontal separator after header
                    if is_header {
                        ui.painter().hline(
                            frame_left..=frame_left + table_width,
                            row_y_max,
                            egui::Stroke::new(1.5, border_color),
                        );
                    }
                }

                // Fallback when defocus-only click did not set pending_focus above.
                let cross_table_edit = global.active_table.is_some_and(|t| t != table_id);
                if edit_state.pending_focus.is_none()
                    && (edit_state.had_focus_last_frame || cross_table_edit)
                {
                    let (pointer_down, pointer_pos) = ui.input(|i| {
                        (
                            i.pointer.primary_pressed() || i.pointer.primary_clicked(),
                            i.pointer.interact_pos(),
                        )
                    });
                    if pointer_down {
                        if let Some(pos) = pointer_pos {
                            if let Some(((row, col), cell_rect)) = cell_click_targets
                                .iter()
                                .rev()
                                .find(|(_, rect)| rect.contains(pos))
                            {
                                let row = *row;
                                let col = *col;
                                if edit_state.focused_cell != Some((row, col)) {
                                    let ef = self
                                        .editor_font
                                        .as_ref()
                                        .cloned()
                                        .unwrap_or(EditorFont::Inter);
                                    let cw = col_widths
                                        .get(col)
                                        .copied()
                                        .unwrap_or(table_width / num_cols as f32);
                                    let inner_w = (cw - cell_h_pad * 2.0).max(20.0);
                                    let text_color = if row == 0 {
                                        colors.heading
                                    } else {
                                        colors.text
                                    };
                                    let cursor_char =
                                        self.data.rows.get(row).and_then(|r| r.get(col)).map(
                                            |cell| {
                                                if cell_contains_math(&cell.text) {
                                                    math_cell_raw_cursor_at_click(
                                                        ui,
                                                        pos,
                                                        *cell_rect,
                                                        &cell.text,
                                                        self.font_size,
                                                        &ef,
                                                        inner_w,
                                                        row == 0,
                                                    )
                                                } else {
                                                    table_cell_raw_cursor_at_click(
                                                        ui,
                                                        pos,
                                                        *cell_rect,
                                                        &cell.text,
                                                        self.font_size,
                                                        &ef,
                                                        text_color,
                                                        colors.code_bg,
                                                        inner_w,
                                                        row == 0,
                                                    )
                                                }
                                            },
                                        );
                                    request_table_cell_focus(
                                        &mut edit_state,
                                        &mut global,
                                        ui,
                                        table_id,
                                        table_line,
                                        row,
                                        col,
                                        cursor_char,
                                    );
                                }
                            }
                        }
                    }
                }

                // ── Column resize handles ──
                if num_cols > 1 {
                    let table_h = (table_bottom_y - table_top_y).max(1.0);
                    let handle_half_w = 3.0_f32;
                    let mut x = frame_left;
                    for ci in 0..num_cols - 1 {
                        x += col_widths.get(ci).copied().unwrap_or(0.0);
                        let handle_rect = egui::Rect::from_min_size(
                            egui::pos2(x - handle_half_w, table_top_y),
                            egui::vec2(handle_half_w * 2.0, table_h),
                        );
                        let handle_id = table_id.with("col_resize").with(ci);
                        let response =
                            ui.interact(handle_rect, handle_id, egui::Sense::click_and_drag());

                        if response.hovered() || response.dragged() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        }

                        if response.dragged() {
                            let delta = response.drag_delta().x;
                            let mut widths = col_widths.clone();
                            let new_left = (widths[ci] + delta).max(min_col_width);
                            let new_right = (widths[ci + 1] - delta).max(min_col_width);
                            if new_left >= min_col_width && new_right >= min_col_width {
                                widths[ci] = new_left;
                                widths[ci + 1] = new_right;
                                edit_state.custom_col_widths = Some(widths);
                            }
                        }

                        if response.double_clicked() {
                            edit_state.custom_col_widths = None;
                        }

                        if response.dragged() {
                            ui.painter().vline(
                                x + response.drag_delta().x,
                                table_top_y..=table_bottom_y,
                                egui::Stroke::new(1.5, border_color),
                            );
                        }
                    }
                }

                // ── Toolbar (add/remove rows, columns, alignment) ──
                if self.show_controls {
                    ui.add_space(2.0);

                    egui::Frame::new()
                        .fill(hover_bg)
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .corner_radius(egui::CornerRadius {
                            nw: 0,
                            ne: 0,
                            sw: 6,
                            se: 6,
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;

                                let add_row_btn = ui.add(
                                    egui::Button::new(
                                        RichText::new(t!("widgets.table.add_row").to_string())
                                            .size(self.font_size * 0.85)
                                            .color(control_color),
                                    )
                                    .frame(false),
                                );
                                if add_row_btn.hovered() {
                                    ui.painter().text(
                                        add_row_btn.rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        t!("widgets.table.add_row").to_string(),
                                        FontId::proportional(self.font_size * 0.85),
                                        control_hover_color,
                                    );
                                }
                                if add_row_btn
                                    .on_hover_text(t!("widgets.table.add_row_tooltip").to_string())
                                    .clicked()
                                {
                                    action = Some(TableAction::AddRow);
                                }

                                let add_col_btn = ui.add(
                                    egui::Button::new(
                                        RichText::new(t!("widgets.table.add_column").to_string())
                                            .size(self.font_size * 0.85)
                                            .color(control_color),
                                    )
                                    .frame(false),
                                );
                                if add_col_btn.hovered() {
                                    ui.painter().text(
                                        add_col_btn.rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        t!("widgets.table.add_column").to_string(),
                                        FontId::proportional(self.font_size * 0.85),
                                        control_hover_color,
                                    );
                                }
                                if add_col_btn
                                    .on_hover_text(
                                        t!("widgets.table.add_column_tooltip").to_string(),
                                    )
                                    .clicked()
                                {
                                    action = Some(TableAction::AddColumn);
                                }

                                if self.data.num_columns > 1 {
                                    ui.add_space(4.0);
                                    ui.separator();
                                    ui.add_space(4.0);

                                    ui.label(
                                        RichText::new(
                                            t!("widgets.table.delete_column_label").to_string(),
                                        )
                                        .size(self.font_size * 0.8)
                                        .color(control_color),
                                    );

                                    for col in 0..self.data.num_columns {
                                        let col_label = format!("{}", col + 1);
                                        let del_col_btn = ui.add(
                                            egui::Button::new(
                                                RichText::new(&col_label)
                                                    .size(self.font_size * 0.8)
                                                    .color(control_color),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(16.0, 16.0)),
                                        );
                                        if del_col_btn.hovered() {
                                            ui.painter().text(
                                                del_col_btn.rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                &col_label,
                                                FontId::proportional(self.font_size * 0.8),
                                                control_hover_color,
                                            );
                                        }
                                        if del_col_btn
                                            .on_hover_text(
                                                t!(
                                                    "widgets.table.delete_column",
                                                    index = (col + 1).to_string()
                                                )
                                                .to_string(),
                                            )
                                            .clicked()
                                        {
                                            action = Some(TableAction::RemoveColumn(col));
                                        }
                                    }
                                }

                                if self.show_alignment_controls && self.data.num_columns > 0 {
                                    ui.add_space(4.0);
                                    ui.separator();
                                    ui.add_space(4.0);

                                    ui.label(
                                        RichText::new(t!("widgets.table.align_label").to_string())
                                            .size(self.font_size * 0.8)
                                            .color(control_color),
                                    );

                                    for col in 0..self.data.num_columns {
                                        let align = self
                                            .data
                                            .alignments
                                            .get(col)
                                            .copied()
                                            .unwrap_or(TableAlignment::None);

                                        let (align_icon, tooltip, use_phosphor) = match align {
                                            TableAlignment::Left => (
                                                TEXT_ALIGN_LEFT,
                                                t!("widgets.table.align_left").to_string(),
                                                true,
                                            ),
                                            TableAlignment::Center => (
                                                TEXT_ALIGN_CENTER,
                                                t!("widgets.table.align_center").to_string(),
                                                true,
                                            ),
                                            TableAlignment::Right => (
                                                TEXT_ALIGN_RIGHT,
                                                t!("widgets.table.align_right").to_string(),
                                                true,
                                            ),
                                            TableAlignment::None => (
                                                "—",
                                                t!("widgets.table.align_none").to_string(),
                                                false,
                                            ),
                                        };

                                        let align_label = if use_phosphor {
                                            phosphor_rich_text(align_icon, self.font_size * 0.8)
                                                .color(control_color)
                                        } else {
                                            RichText::new(align_icon)
                                                .size(self.font_size * 0.8)
                                                .color(control_color)
                                        };

                                        let align_btn =
                                            ui.add(egui::Button::new(align_label).frame(false));
                                        if align_btn
                                            .on_hover_text(format!("{} (click to cycle)", tooltip))
                                            .clicked()
                                        {
                                            action = Some(TableAction::CycleAlignment(col));
                                        }
                                    }
                                }
                            });
                        });
                }
            });

        ui.add_space(4.0);

        // Apply the action (after the UI iteration is complete)
        // Actions like add/remove row/column should trigger immediate change
        if let Some(action) = action {
            changed = true;
            match action {
                TableAction::AddRow => self.data.add_row(),
                TableAction::InsertRow(idx) => self.data.insert_row(idx),
                TableAction::RemoveRow(idx) => self.data.remove_row(idx),
                TableAction::AddColumn => self.data.add_column(),
                TableAction::InsertColumn(idx) => self.data.insert_column(idx),
                TableAction::RemoveColumn(idx) => self.data.remove_column(idx),
                TableAction::CycleAlignment(col) => self.data.cycle_column_alignment(col),
            }
            // Clear content_modified since we're committing via action
            edit_state.content_modified = false;
        }

        // Detect focus loss: had focus last frame but not this frame.
        // A click on another cell defocuses the TextEdit first; treat pointer-over-cell
        // as in-table navigation (do not commit) even if pending_focus was not set yet.
        let pointer_on_cell = ui.ctx().input(|i| {
            i.pointer.interact_pos().is_some_and(|pos| {
                i.pointer.any_pressed()
                    && cell_click_targets
                        .iter()
                        .any(|(_, rect)| rect.contains(pos))
            })
        });
        let focus_lost = edit_state.had_focus_last_frame
            && !any_cell_has_focus
            && edit_state.pending_focus.is_none()
            && !pointer_on_cell;

        if focus_lost && edit_state.content_modified && edit_state.pending_focus.is_none() {
            // Always defer: egui reports focus loss on mouse *release* (any_pressed is false),
            // and tables below us in the document have not run yet to set pending_cell.
            edit_state.defer_commit = true;
            edit_state.defer_commit_age = 0;
        }

        // RenderedEditSession asked us to flush now (user moved to a non-table block).
        // Bypass the focus-loss defer cycle so source updates on this frame.
        if force_commit_requested && edit_state.content_modified {
            changed = true;
            edit_state.content_modified = false;
            edit_state.defer_commit = false;
            edit_state.defer_commit_age = 0;
            if global.active_table == Some(table_id) {
                global.active_table = None;
                global.active_cell = None;
            }
            crate::diag::event(
                "table_force_commit",
                format!("table {:?} committed via session signal", table_id),
            );
        } else if force_commit_requested {
            // Signal arrived but no dirty edits to flush; clear defer bookkeeping anyway
            // so a previously-deferred commit does not linger as a phantom write.
            edit_state.defer_commit = false;
            edit_state.defer_commit_age = 0;
        }

        // Update focus tracking for next frame
        edit_state.had_focus_last_frame = any_cell_has_focus;

        if edit_state.defer_commit {
            edit_state.defer_commit_age = edit_state.defer_commit_age.saturating_add(1);
            if edit_state.defer_commit_age >= 2 {
                let commit_now = match global.pending_cell {
                    None => true,
                    Some((tid, _, _)) if tid != table_id => global.active_table == Some(tid),
                    Some((tid, _, _)) if tid == table_id => false,
                    _ => false,
                };
                if commit_now {
                    changed = true;
                    edit_state.content_modified = false;
                    edit_state.defer_commit = false;
                    edit_state.defer_commit_age = 0;
                    if global.active_table == Some(table_id) {
                        global.active_table = None;
                        global.active_cell = None;
                    }
                } else if edit_state.defer_commit_age >= 8 {
                    // Safety valve: pending_cell never resolved (e.g. focus race).
                    edit_state.defer_commit = false;
                    edit_state.defer_commit_age = 0;
                    edit_state.content_modified = false;
                    crate::diag::event(
                        "table_defer_aborted",
                        format!("table {:?} gave up waiting for pending_cell", table_id),
                    );
                }
            }
        }

        if any_cell_has_focus {
            global.active_table = Some(table_id);
            global.active_cell = edit_state.focused_cell;
        } else if edit_state.pending_focus.is_some() {
            global.active_table = Some(table_id);
            global.active_cell = edit_state.pending_focus;
        }

        // Check if any cell has focus (for output)
        let has_focus = any_cell_has_focus;

        // Effective interaction target — prefer next-frame intent (clicks/Tab navigation)
        // over current focus so callers (RenderedEditSession) can update active block
        // without a one-frame lag.
        //
        // `edit_state.focused_cell` is sticky inside the widget (only assigned when a
        // cell reports `response.has_focus()`, never cleared on focus loss). Reporting
        // it unconditionally would falsely re-activate the cell to the session the
        // frame AFTER the user clicked a heading/paragraph, ping-ponging focus.
        // Gate on actual current focus or in-flight focus intent.
        let focused_cell_out = if any_cell_has_focus || edit_state.pending_focus.is_some() {
            edit_state.pending_focus.or(edit_state.focused_cell)
        } else {
            None
        };

        let pending_focus_dbg = edit_state.pending_focus;
        let pending_cell_dbg = global.pending_cell;
        let defer_commit_dbg = edit_state.defer_commit;
        let defer_commit_age_dbg = edit_state.defer_commit_age;

        save_table_global_focus(ui, global);

        // Save the edit state back to memory
        ui.memory_mut(|mem| {
            mem.data
                .insert_temp(table_id.with("edit_state"), edit_state);
        });

        // Generate markdown output
        let markdown = self.data.to_markdown();

        // Only report as modified when explicitly set (focus lost with edits, or action performed)
        // Don't use markdown comparison - edits are buffered until focus leaves the table
        if changed {
            crate::diag::event(
                "table_commit",
                format!(
                    "table {:?} rows={} defer={} pending_focus={:?}",
                    table_id,
                    self.data.rows.len(),
                    defer_commit_dbg,
                    pending_focus_dbg
                ),
            );
        } else if defer_commit_dbg {
            crate::diag::event(
                "table_defer_commit",
                format!(
                    "table {:?} age={} pending_cell={:?}",
                    table_id, defer_commit_age_dbg, pending_cell_dbg
                ),
            );
        }

        if changed {
            WidgetOutput::modified(markdown)
                .with_focus(has_focus)
                .with_focused_cell(focused_cell_out)
        } else {
            WidgetOutput::unchanged(markdown)
                .with_focus(has_focus)
                .with_focused_cell(focused_cell_out)
        }
    }
}

/// Internal enum for table modification actions.
#[derive(Debug, Clone)]
enum TableAction {
    AddRow,
    InsertRow(usize),
    RemoveRow(usize),
    AddColumn,
    InsertColumn(usize),
    RemoveColumn(usize),
    CycleAlignment(usize),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_force_commit_signal_roundtrip() {
        let ctx = egui::Context::default();
        signal_table_force_commit(&ctx, 1, 5);
        // Stored via ctx.data_mut, readable via ctx.data
        let stored: bool = ctx
            .data(|d| d.get_temp::<bool>(table_force_commit_id(1, 5)))
            .unwrap_or(false);
        assert!(stored, "signal should be persisted in egui temp data");

        // Different table_line — independent slot
        let other: bool = ctx
            .data(|d| d.get_temp::<bool>(table_force_commit_id(1, 6)))
            .unwrap_or(false);
        assert!(!other);

        // Different tab_id — independent slot
        let other_tab: bool = ctx
            .data(|d| d.get_temp::<bool>(table_force_commit_id(2, 5)))
            .unwrap_or(false);
        assert!(!other_tab);
    }

    #[test]
    fn test_table_force_commit_take_is_one_shot() {
        let ctx = egui::Context::default();
        signal_table_force_commit(&ctx, 3, 9);

        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                assert!(
                    take_table_force_commit(ui, 3, 9),
                    "first take should observe the signal"
                );
                assert!(
                    !take_table_force_commit(ui, 3, 9),
                    "second take should be cleared"
                );
            });
        });
    }

    #[test]
    fn test_table_cell_data_new() {
        let cell = TableCellData::new("Test content");
        assert_eq!(cell.text, "Test content");
    }

    #[test]
    fn test_table_data_new() {
        let table = TableData::new(3, 2);
        assert_eq!(table.num_columns, 3);
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.alignments.len(), 3);
        assert!(table.rows[0].iter().all(|c| c.text.is_empty()));
    }

    #[test]
    fn test_table_data_add_row() {
        let mut table = TableData::new(2, 1);
        assert_eq!(table.rows.len(), 1);
        table.add_row();
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[1].len(), 2);
    }

    #[test]
    fn test_table_data_insert_row() {
        let mut table = TableData::new(2, 2);
        table.rows[0][0].text = "Header".to_string();
        table.rows[1][0].text = "Data".to_string();

        table.insert_row(1);
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0][0].text, "Header");
        assert_eq!(table.rows[1][0].text, ""); // New row
        assert_eq!(table.rows[2][0].text, "Data");
    }

    #[test]
    fn test_table_data_remove_row() {
        let mut table = TableData::new(2, 3);
        table.rows[0][0].text = "Header".to_string();
        table.rows[1][0].text = "Row 1".to_string();
        table.rows[2][0].text = "Row 2".to_string();

        table.remove_row(1);
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[1][0].text, "Row 2");
    }

    #[test]
    fn test_table_data_remove_row_protects_last() {
        let mut table = TableData::new(2, 1);
        table.remove_row(0);
        assert_eq!(table.rows.len(), 1); // Should not remove last row
    }

    #[test]
    fn test_table_data_add_column() {
        let mut table = TableData::new(2, 2);
        table.add_column();
        assert_eq!(table.num_columns, 3);
        assert_eq!(table.alignments.len(), 3);
        assert_eq!(table.rows[0].len(), 3);
        assert_eq!(table.rows[1].len(), 3);
    }

    #[test]
    fn test_table_data_insert_column() {
        let mut table = TableData::new(2, 2);
        table.rows[0][0].text = "Col1".to_string();
        table.rows[0][1].text = "Col2".to_string();

        table.insert_column(1);
        assert_eq!(table.num_columns, 3);
        assert_eq!(table.rows[0][0].text, "Col1");
        assert_eq!(table.rows[0][1].text, ""); // New column
        assert_eq!(table.rows[0][2].text, "Col2");
    }

    #[test]
    fn test_table_data_remove_column() {
        let mut table = TableData::new(3, 2);
        table.rows[0][0].text = "A".to_string();
        table.rows[0][1].text = "B".to_string();
        table.rows[0][2].text = "C".to_string();

        table.remove_column(1);
        assert_eq!(table.num_columns, 2);
        assert_eq!(table.rows[0].len(), 2);
        assert_eq!(table.rows[0][0].text, "A");
        assert_eq!(table.rows[0][1].text, "C");
    }

    #[test]
    fn test_table_data_remove_column_protects_last() {
        let mut table = TableData::new(1, 2);
        table.remove_column(0);
        assert_eq!(table.num_columns, 1); // Should not remove last column
    }

    #[test]
    fn test_table_data_set_alignment() {
        use crate::markdown::parser::TableAlignment;

        let mut table = TableData::new(3, 2);
        table.set_column_alignment(0, TableAlignment::Left);
        table.set_column_alignment(1, TableAlignment::Center);
        table.set_column_alignment(2, TableAlignment::Right);

        assert_eq!(table.alignments[0], TableAlignment::Left);
        assert_eq!(table.alignments[1], TableAlignment::Center);
        assert_eq!(table.alignments[2], TableAlignment::Right);
    }

    #[test]
    fn test_table_data_cycle_alignment() {
        use crate::markdown::parser::TableAlignment;

        let mut table = TableData::new(1, 1);
        assert_eq!(table.alignments[0], TableAlignment::None);

        table.cycle_column_alignment(0);
        assert_eq!(table.alignments[0], TableAlignment::Left);

        table.cycle_column_alignment(0);
        assert_eq!(table.alignments[0], TableAlignment::Center);

        table.cycle_column_alignment(0);
        assert_eq!(table.alignments[0], TableAlignment::Right);

        table.cycle_column_alignment(0);
        assert_eq!(table.alignments[0], TableAlignment::None);
    }

    #[test]
    fn test_table_data_to_markdown_basic() {
        let mut table = TableData::new(2, 2);
        table.rows[0][0].text = "Header 1".to_string();
        table.rows[0][1].text = "Header 2".to_string();
        table.rows[1][0].text = "Cell 1".to_string();
        table.rows[1][1].text = "Cell 2".to_string();

        let markdown = table.to_markdown();
        assert!(markdown.contains("| Header 1"));
        assert!(markdown.contains("| Header 2"));
        assert!(markdown.contains("| Cell 1"));
        assert!(markdown.contains("| Cell 2"));
        assert!(markdown.contains("---")); // Separator
    }

    #[test]
    fn test_table_data_to_markdown_with_alignment() {
        use crate::markdown::parser::TableAlignment;

        let mut table = TableData::new(3, 2);
        table.rows[0][0].text = "Left".to_string();
        table.rows[0][1].text = "Center".to_string();
        table.rows[0][2].text = "Right".to_string();
        table.rows[1][0].text = "A".to_string();
        table.rows[1][1].text = "B".to_string();
        table.rows[1][2].text = "C".to_string();

        table.set_column_alignment(0, TableAlignment::Left);
        table.set_column_alignment(1, TableAlignment::Center);
        table.set_column_alignment(2, TableAlignment::Right);

        let markdown = table.to_markdown();
        assert!(markdown.contains(":--")); // Left align
        assert!(markdown.contains(":-")); // Center starts with :
        assert!(markdown.contains("-:")); // Right align ends with :
    }

    #[test]
    fn test_table_data_to_markdown_empty() {
        let table = TableData::new(0, 0);
        assert_eq!(table.to_markdown(), "");
    }

    #[test]
    fn test_table_row_count() {
        let table = TableData::new(2, 5);
        assert_eq!(table.row_count(), 5);
    }

    #[test]
    fn test_table_has_header() {
        let table = TableData::new(2, 2);
        assert!(table.has_header());

        let empty_table = TableData {
            rows: vec![],
            alignments: vec![],
            num_columns: 0,
        };
        assert!(!empty_table.has_header());
    }

    #[test]
    fn test_table_cell_galley_height_covers_logical_box() {
        let ctx = egui::Context::default();
        let mut galley = None;
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            galley = Some(ui.fonts_mut(|fonts| {
                fonts.layout_no_wrap(
                    "测试 Test".to_owned(),
                    egui::FontId::proportional(14.0),
                    egui::Color32::WHITE,
                )
            }));
        });
        let galley = galley.expect("galley");
        let height = table_cell_galley_height(&galley);
        assert!(height >= galley.size().y);
    }
}
