#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::only_used_in_recursion)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::needless_range_loop)]

use super::*;

// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
// Viewport Culling
// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

/// Extra pixels above and below the viewport to pre-render, avoiding pop-in
/// during fast scrolling.
pub(super) const VIEWPORT_OVERSCAN_PX: f32 = 500.0;

/// Spacing between rendered blocks (must match the `item_spacing.y` set during layout).
pub(super) const BLOCK_ITEM_SPACING_Y: f32 = 1.0;

/// Extra vertical space after block-level paragraphs (and code blocks) so consecutive
/// paragraphs are visibly separated; ~0.5em at 32px line height. Included in viewport
/// block height measurements via `render_node` layout (not added to `BLOCK_ITEM_SPACING_Y`).
pub(super) const PARAGRAPH_TRAILING_SPACE_Y: f32 = 16.0;

/// Max blocks to newly measure (via full egui render) per frame during the
/// progressive measurement pass.  Keeps first-frame cost bounded for large
/// documents (10K+ blocks) while the scroll position self-corrects.
pub(super) const MAX_NEW_MEASUREMENTS_PER_FRAME: usize = 20;

/// Baseline pixels-per-line used for heuristic height estimates when a block
/// has never been rendered. Matches the 15 px body font at rendered line spacing.
pub(super) const ESTIMATED_LINE_HEIGHT_PX: f32 =
    15.0 * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR;

/// Cached block positions for the rendered view, stored in egui temp memory.
/// Invalidated when content version, width, font size, or fold signature changes.
#[derive(Clone)]
pub(super) struct ViewportCullingState {
    pub(super) content_version: u64,
    pub(super) available_width: f32,
    pub(super) font_size: f32,
    /// Y offset where each block starts (includes inter-block spacing).
    pub(super) block_start_y: Vec<f32>,
    /// Rendered height of each top-level block (excludes `BLOCK_ITEM_SPACING_Y` between
    /// blocks; includes in-flow spacing such as [`PARAGRAPH_TRAILING_SPACE_Y`] after
    /// paragraphs and code blocks).
    pub(super) block_heights: Vec<f32>,
    /// Total content height (blocks + spacing), measured from the layout.
    pub(super) total_height: f32,
    /// Per-block flag: `true` = height was obtained from a real egui render or
    /// the block-height cache; `false` = heuristic estimate only.
    pub(super) block_measured: Vec<bool>,
    /// `(start_line, end_line)` per top-level block — used to reuse layout when only
    /// inline content changes (e.g. task checkbox toggles) without remeasuring.
    pub(super) block_line_ranges: Vec<(usize, usize)>,
    /// Hash of the folded-heading set; a change invalidates cached heights.
    pub(super) fold_signature: u64,
}

pub(super) fn block_line_ranges_from_nodes(children: &[MarkdownNode]) -> Vec<(usize, usize)> {
    children
        .iter()
        .map(|n| (n.start_line, n.end_line))
        .collect()
}

pub(super) fn block_structure_matches(
    ranges: &[(usize, usize)],
    children: &[MarkdownNode],
) -> bool {
    !ranges.is_empty()
        && ranges.len() == children.len()
        && ranges
            .iter()
            .zip(children.iter())
            .all(|(&(s, e), n)| n.start_line == s && n.end_line == e)
}

/// True when the user is actively scrolling (wheel or scrollbar drag), not merely clicking.
pub(super) fn is_active_scroll_input(ui: &Ui) -> bool {
    ui.input(|i| {
        i.smooth_scroll_delta.y.abs() > 0.5
            || (i.pointer.any_down() && i.pointer.is_decidedly_dragging())
    })
}

// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
// Block Source Extraction (for per-block height caching)
// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

/// Byte offset of the start of each line.
/// `offsets[0]` = byte start of line 1, `offsets[1]` = byte start of line 2, etc.
pub(super) fn line_start_byte_offsets(content: &str) -> Vec<usize> {
    let mut offsets = vec![0];
    for (i, &b) in content.as_bytes().iter().enumerate() {
        if b == b'\n' {
            offsets.push(i + 1);
        }
    }
    offsets
}

/// Extract the source text for a block spanning `start_line..=end_line` (1-indexed).
pub(super) fn block_source_slice<'a>(
    content: &'a str,
    offsets: &[usize],
    start_line: usize,
    end_line: usize,
) -> &'a str {
    if start_line == 0 || end_line == 0 || offsets.is_empty() {
        return "";
    }
    let start = offsets
        .get(start_line.saturating_sub(1))
        .copied()
        .unwrap_or(0);
    let end = offsets.get(end_line).copied().unwrap_or(content.len());
    &content[start..end.min(content.len())]
}

/// Heuristic height for a block that has never been rendered.
/// Uses `(end_line - start_line + 1) * ESTIMATED_LINE_HEIGHT_PX` as baseline,
/// with a small per-block minimum to avoid zero-height placeholders.
pub(super) fn estimate_block_height(start_line: usize, end_line: usize) -> f32 {
    let lines = if end_line >= start_line {
        (end_line - start_line + 1) as f32
    } else {
        1.0
    };
    (lines * ESTIMATED_LINE_HEIGHT_PX).max(ESTIMATED_LINE_HEIGHT_PX)
}

// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
// Rendered View Search Highlight Overlay
// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

/// Converts a byte position in the source to a 1-indexed line number.
pub(super) fn byte_pos_to_line_1indexed(line_offsets: &[usize], byte_pos: usize) -> usize {
    match line_offsets.binary_search(&byte_pos) {
        Ok(idx) => idx + 1,
        Err(idx) => idx, // idx is the line whose start is > byte_pos, so line = idx
    }
}

/// Paints search highlight overlays for matches that fall within a rendered block.
///
/// For table blocks, highlights are subdivided into per-row strips.
/// For other blocks (paragraphs, headings), a full-width strip is painted.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_rendered_search_highlights(
    ui: &Ui,
    search_highlights: &[(usize, usize)],
    current_match: usize,
    content: &str,
    line_offsets: &[usize],
    node_start_line: usize,
    node_end_line: usize,
    block_y_top: f32,
    block_y_bottom: f32,
    block_left: f32,
    block_right: f32,
    is_table: bool,
    is_dark: bool,
) {
    if search_highlights.is_empty() || node_start_line == 0 {
        return;
    }

    let block_start_byte = line_offsets
        .get(node_start_line.saturating_sub(1))
        .copied()
        .unwrap_or(0);
    let block_end_byte = line_offsets
        .get(node_end_line)
        .copied()
        .unwrap_or(content.len());

    let current_match_color = if is_dark {
        Color32::from_rgba_unmultiplied(255, 200, 0, 100)
    } else {
        Color32::from_rgba_unmultiplied(255, 220, 0, 120)
    };
    let other_match_color = if is_dark {
        Color32::from_rgba_unmultiplied(180, 150, 50, 60)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 100, 80)
    };

    let block_height = block_y_bottom - block_y_top;
    let total_source_lines = node_end_line.saturating_sub(node_start_line) + 1;
    if block_height <= 0.0 || total_source_lines == 0 {
        return;
    }

    let painter = ui.painter();

    for (idx, &(match_start, match_end)) in search_highlights.iter().enumerate() {
        if match_end <= block_start_byte || match_start >= block_end_byte {
            continue;
        }

        let color = if idx == current_match {
            current_match_color
        } else {
            other_match_color
        };

        let match_line = byte_pos_to_line_1indexed(line_offsets, match_start);

        if is_table {
            // Table: subdivide into rows. Each source line = one visual row,
            // except the separator line (start_line + 1) is collapsed.
            let table_lines = total_source_lines;
            let visual_rows = if table_lines > 2 {
                table_lines - 1 // header + data rows (separator merged)
            } else {
                table_lines.max(1)
            };
            let row_height = block_height / visual_rows as f32;

            let offset_from_start = match_line.saturating_sub(node_start_line);
            let visual_row = if offset_from_start == 0 {
                0 // header
            } else if offset_from_start == 1 {
                continue; // separator line â€” skip
            } else {
                offset_from_start - 1 // data rows shifted by 1 (separator removed)
            };

            let row_y = block_y_top + visual_row as f32 * row_height;
            let highlight_rect = egui::Rect::from_min_max(
                egui::Pos2::new(block_left, row_y),
                egui::Pos2::new(block_right, row_y + row_height),
            );
            painter.rect_filled(highlight_rect, 2.0, color);
        } else {
            // Non-table block: paint a proportional strip
            let line_frac =
                (match_line.saturating_sub(node_start_line)) as f32 / total_source_lines as f32;
            let approx_line_height = block_height / total_source_lines as f32;
            let y = block_y_top + line_frac * block_height;
            let highlight_rect = egui::Rect::from_min_max(
                egui::Pos2::new(block_left, y),
                egui::Pos2::new(block_right, (y + approx_line_height).min(block_y_bottom)),
            );
            painter.rect_filled(highlight_rect, 2.0, color);
        }
    }
}

/// Top-level blocks hidden by folded heading sections.
///
/// A folded heading hides everything up to the next heading of the same or a
/// higher level; nested folds fall out of the same linear walk.
pub(super) fn compute_hidden_blocks(
    blocks: &[MarkdownNode],
    folded: &std::collections::HashSet<usize>,
) -> Vec<bool> {
    let mut hidden = vec![false; blocks.len()];
    let mut fold_level: Option<u8> = None;
    for (index, block) in blocks.iter().enumerate() {
        let level = match &block.node_type {
            MarkdownNodeType::Heading { level, .. } => Some(*level as u8),
            _ => None,
        };
        match level {
            Some(level) => {
                // Still inside an outer folded section.
                if fold_level.is_some_and(|folded_level| level > folded_level) {
                    hidden[index] = true;
                    continue;
                }
                // Same or higher level closes the previous section.
                fold_level = None;
                if folded.contains(&block.start_line) {
                    fold_level = Some(level);
                }
            }
            None => {
                if fold_level.is_some() {
                    hidden[index] = true;
                }
            }
        }
    }
    hidden
}

/// Stable hash of the folded-heading set, used to invalidate cached heights.
pub(super) fn fold_signature(folded: &std::collections::HashSet<usize>) -> u64 {
    let mut lines: Vec<usize> = folded.iter().copied().collect();
    lines.sort_unstable();
    lines.iter().fold(0u64, |acc, &line| {
        acc.wrapping_mul(1_099_511_628_211)
            .wrapping_add(line as u64 + 1)
    })
}

/// Accumulate block start offsets, adding inter-block spacing only where a
/// visible block is followed by another visible block.
///
/// Folded blocks contribute zero height and no spacing, so the scroll range
/// shrinks exactly by the hidden content.
pub(super) fn accumulate_block_offsets(heights: &[f32], hidden: &[bool]) -> (Vec<f32>, f32) {
    let is_hidden = |i: usize| hidden.get(i).copied().unwrap_or(false);
    let last_visible = (0..heights.len()).rev().find(|&i| !is_hidden(i));
    let mut start_y = Vec::with_capacity(heights.len());
    let mut y = 0.0f32;
    for (i, &h) in heights.iter().enumerate() {
        start_y.push(y);
        // Hidden blocks contribute no height even if a stale measurement remains.
        y += if is_hidden(i) { 0.0 } else { h };
        if Some(i) != last_visible && !is_hidden(i) {
            y += BLOCK_ITEM_SPACING_Y;
        }
    }
    (start_y, y)
}
