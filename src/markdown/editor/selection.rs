//! Cross-block text selection for the rendered (WYSIWYG) editor.
//!
//! The rendered editor lays out each top-level block independently, so there
//! is no single `TextEdit` that owns a document-wide selection. This module
//! keeps a lightweight content-char range selection (`anchor_char`,
//! `focus_char`) plus per-block geometry captured each frame, so drag
//! selection can span multiple blocks, paint highlights, and copy source text.

use eframe::egui::{pos2, Pos2, Rect};

/// Document-wide selection expressed as character offsets into the markdown
/// source. Offsets are in `char` units (not bytes).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderedSelection {
    /// Character offset where the selection started.
    pub anchor_char: usize,
    /// Character offset of the moving end.
    pub focus_char: usize,
}

impl RenderedSelection {
    /// True when there is nothing selected.
    pub fn is_empty(&self) -> bool {
        self.anchor_char == self.focus_char
    }

    /// Selection range ordered so start <= end.
    pub fn ordered(&self) -> (usize, usize) {
        if self.anchor_char <= self.focus_char {
            (self.anchor_char, self.focus_char)
        } else {
            (self.focus_char, self.anchor_char)
        }
    }
}

/// Per-block geometry captured while rendering a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockSelectionView {
    /// Screen rectangle of the whole block.
    pub rect: Rect,
    /// Character offset of the block's first source character.
    pub char_start: usize,
    /// Character offset just past the block's last source character.
    pub char_end: usize,
    /// Character length of each source line inside the block (for approximate
    /// y -> line -> char mapping).
    pub line_chars: Vec<usize>,
}

impl BlockSelectionView {
    /// Build a view from a rendered block rect and its source slice.
    pub fn new(rect: Rect, char_start: usize, source_slice: &str) -> Self {
        let line_chars: Vec<usize> = if source_slice.is_empty() {
            Vec::new()
        } else {
            source_slice
                .split('\n')
                .map(|line| line.chars().count())
                .collect()
        };
        let total_chars = source_slice.chars().count();
        Self {
            rect,
            char_start,
            char_end: char_start + total_chars,
            line_chars,
        }
    }
}

/// Prefix character offsets for each line start in `content`.
///
/// Index `i` is the char offset of line `i` (0-based). Length is lines + 1.
pub fn line_start_char_offsets(content: &str) -> Vec<usize> {
    let mut out = Vec::with_capacity(content.len() / 32 + 2);
    out.push(0);
    let mut chars = 0usize;
    for ch in content.chars() {
        chars += 1;
        if ch == '\n' {
            out.push(chars);
        }
    }
    out
}

/// Content char offset for the start of 1-indexed `line`.
pub fn char_offset_for_line(offsets: &[usize], line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    offsets
        .get(line.saturating_sub(1))
        .copied()
        .unwrap_or_else(|| offsets.last().copied().unwrap_or(0))
}

/// Content char offset for the end of 1-indexed `end_line` (exclusive).
pub fn char_offset_after_line(offsets: &[usize], end_line: usize) -> usize {
    offsets
        .get(end_line)
        .copied()
        .unwrap_or_else(|| offsets.last().copied().unwrap_or(0))
}

/// Map a screen point to a content char offset using rendered block views.
///
/// Returns `None` when there are no views. Points above the first block map
/// to its start; points below the last map to its end.
pub fn char_at_point(views: &[BlockSelectionView], pos: Pos2) -> Option<usize> {
    let first = views.first()?;
    let last = views.last()?;
    if pos.y <= first.rect.top() {
        return Some(first.char_start);
    }
    if pos.y >= last.rect.bottom() {
        return Some(last.char_end);
    }
    let view = views
        .iter()
        .find(|v| pos.y >= v.rect.top() && pos.y <= v.rect.bottom())
        .or_else(|| {
            views.iter().min_by(|a, b| {
                let da = (pos.y - a.rect.center().y).abs();
                let db = (pos.y - b.rect.center().y).abs();
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
        })?;
    Some(char_at_point_in_block(view, pos))
}

/// Map a screen point to a char offset inside a single block view.
pub fn char_at_point_in_block(view: &BlockSelectionView, pos: Pos2) -> usize {
    let rect = view.rect;
    if pos.y <= rect.top() {
        return view.char_start;
    }
    if pos.y >= rect.bottom() {
        return view.char_end;
    }
    let x_ratio = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
    if view.line_chars.is_empty() {
        return view.char_start;
    }
    let total_lines = view.line_chars.len();
    let line_idx = (((pos.y - rect.top()) / rect.height().max(1.0)) * total_lines as f32)
        .floor()
        .clamp(0.0, (total_lines - 1) as f32) as usize;
    // Each newline occupies one char between lines.
    let chars_before_line: usize = view.line_chars[..line_idx].iter().sum::<usize>() + line_idx;
    let line_len = view.line_chars[line_idx];
    let within_line = (x_ratio * line_len as f32).round() as usize;
    (view.char_start + chars_before_line + within_line).min(view.char_end)
}

/// Highlight rectangle for a block view given the selection.
///
/// Returns `None` when the block does not intersect the selection. A fully
/// selected block returns its whole rect; partial single-line selections use
/// a horizontal split; partial multi-line selections use a vertical split.
pub fn highlight_rect(view: &BlockSelectionView, selection: &RenderedSelection) -> Option<Rect> {
    if selection.is_empty() {
        return None;
    }
    let (start, end) = selection.ordered();
    if end <= view.char_start || start >= view.char_end {
        return None;
    }
    if start <= view.char_start && end >= view.char_end {
        return Some(view.rect);
    }
    let span = (view.char_end - view.char_start).max(1) as f32;
    let local_start = start.saturating_sub(view.char_start) as f32 / span;
    let local_end = end.saturating_sub(view.char_start) as f32 / span;
    if view.line_chars.len() <= 1 {
        let x0 = view.rect.left() + view.rect.width() * local_start.clamp(0.0, 1.0);
        let x1 = view.rect.left() + view.rect.width() * local_end.clamp(0.0, 1.0);
        return Some(Rect::from_min_max(
            pos2(x0, view.rect.top()),
            pos2(x1.max(x0 + 1.0), view.rect.bottom()),
        ));
    }
    let y0 = view.rect.top() + view.rect.height() * local_start.clamp(0.0, 1.0);
    let y1 = view.rect.top() + view.rect.height() * local_end.clamp(0.0, 1.0);
    Some(Rect::from_min_max(
        pos2(view.rect.left(), y0),
        pos2(view.rect.right(), y1.max(y0 + 1.0)),
    ))
}

/// Extract the selected source text (char-based offsets clamped to content).
pub fn selection_source_slice(content: &str, selection: &RenderedSelection) -> String {
    if selection.is_empty() {
        return String::new();
    }
    let (start, end) = selection.ordered();
    content
        .chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

/// Handle cross-block copy for the rendered editor.
///
/// `egui-winit` maps `Ctrl/Cmd+C` to `egui::Event::Copy` and returns early
/// before emitting `Key::C`, so the copy gesture must be read from
/// `Event::Copy`. The event is consumed only when a non-empty cross-block
/// selection exists; otherwise focused `TextEdit`s keep their native copy path.
/// When consumed, the selected source text is placed on the clipboard and the
/// function returns `true`.
pub(crate) fn handle_cross_block_copy(
    ctx: &eframe::egui::Context,
    selection: Option<RenderedSelection>,
    content: &str,
) -> bool {
    let has_cross_block_selection = selection.is_some_and(|s| !s.is_empty());
    let copy_requested = ctx.input_mut(|i| {
        let found = i
            .events
            .iter()
            .any(|e| matches!(e, eframe::egui::Event::Copy));
        if found && has_cross_block_selection {
            i.events.retain(|e| !matches!(e, eframe::egui::Event::Copy));
            true
        } else {
            false
        }
    });
    if !copy_requested {
        return false;
    }
    let Some(sel) = selection else {
        return false;
    };
    let text = selection_source_slice(content, &sel);
    if text.is_empty() {
        return false;
    }
    ctx.copy_text(text);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(rect: Rect, char_start: usize, text: &str) -> BlockSelectionView {
        BlockSelectionView::new(rect, char_start, text)
    }

    #[test]
    fn selection_ordering_and_emptiness() {
        let sel = RenderedSelection {
            anchor_char: 10,
            focus_char: 3,
        };
        assert!(!sel.is_empty());
        assert_eq!(sel.ordered(), (3, 10));
        assert!(RenderedSelection::default().is_empty());
    }

    #[test]
    fn line_offsets_count_chars() {
        let content = "abc\ndef\n";
        let offsets = line_start_char_offsets(content);
        assert_eq!(offsets, vec![0, 4, 8]);
        assert_eq!(char_offset_for_line(&offsets, 2), 4);
        assert_eq!(char_offset_after_line(&offsets, 2), 8);
        assert_eq!(char_offset_after_line(&offsets, 9), 8);
    }

    #[test]
    fn highlight_full_and_missing_blocks() {
        let v = view(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 40.0)),
            0,
            "hello",
        );
        // No selection -> None
        assert_eq!(highlight_rect(&v, &RenderedSelection::default()), None);
        // Selection outside block -> None
        let outside = RenderedSelection {
            anchor_char: 10,
            focus_char: 20,
        };
        assert_eq!(highlight_rect(&v, &outside), None);
        // Full block selection
        let full = RenderedSelection {
            anchor_char: 0,
            focus_char: 5,
        };
        assert_eq!(highlight_rect(&v, &full), Some(v.rect));
    }

    #[test]
    fn char_at_point_maps_block_lines() {
        let v = view(
            Rect::from_min_max(pos2(10.0, 100.0), pos2(110.0, 140.0)),
            5,
            "ab\ncd",
        );
        // Top-left of block
        assert_eq!(char_at_point_in_block(&v, pos2(10.0, 100.0)), 5);
        // Bottom-right
        assert_eq!(char_at_point_in_block(&v, pos2(110.0, 140.0)), 10);
        assert_eq!(char_at_point(&[v], pos2(50.0, 10.0)), Some(5));
    }

    #[test]
    fn selection_source_slice_extracts_chars() {
        let content = "alpha beta";
        let sel = RenderedSelection {
            anchor_char: 6,
            focus_char: 10,
        };
        assert_eq!(selection_source_slice(content, &sel), "beta");
        let reverse = RenderedSelection {
            anchor_char: 10,
            focus_char: 6,
        };
        assert_eq!(selection_source_slice(content, &reverse), "beta");
    }

    #[test]
    fn copy_event_produces_copy_text_command() {
        let ctx = eframe::egui::Context::default();
        let mut raw = eframe::egui::RawInput::default();
        raw.events.push(eframe::egui::Event::Copy);
        let sel = RenderedSelection {
            anchor_char: 0,
            focus_char: 4,
        };
        let output = ctx.run_ui(raw, |ctx| {
            assert!(handle_cross_block_copy(ctx, Some(sel), "选中内容"));
        });
        assert!(output
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, eframe::egui::OutputCommand::CopyText(s) if s == "选中内容")));
    }

    #[test]
    fn copy_event_ignored_without_selection() {
        let ctx = eframe::egui::Context::default();
        let mut raw = eframe::egui::RawInput::default();
        raw.events.push(eframe::egui::Event::Copy);
        let output = ctx.run_ui(raw, |ctx| {
            assert!(!handle_cross_block_copy(ctx, None, "abc"));
            assert!(!handle_cross_block_copy(
                ctx,
                Some(RenderedSelection::default()),
                "abc"
            ));
        });
        // No selection: the Copy event is left for focused TextEdits.
        assert!(!output
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, eframe::egui::OutputCommand::CopyText(_))));
    }
}
