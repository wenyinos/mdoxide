//! Inline-marker folding for the rendered editor's formatted-block edit mode.
//!
//! V mode edits formatted blocks in a `TextEdit` over raw markdown. To make
//! editing feel WYSIWYG, paired inline delimiters (`**`, `*`, `~~`, `` ` ``,
//! and `[text](url)`) are visually collapsed when the caret is outside the
//! span, and expanded when the caret is inside.
//!
//! The marker characters stay in the buffer (so cursor indices / undo / source
//! stay untouched); the layouter paints hidden markers with a transparent
//! near-zero-size `TextFormat` so they consume virtually no width.

use eframe::egui::{self, Color32, FontFamily, FontId, Ui};

fn take_leading(first: &mut bool, leading: f32) -> f32 {
    if *first {
        *first = false;
        leading
    } else {
        0.0
    }
}

/// Character range of a paired inline span's delimiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineMarkerSpan {
    /// Char index of the opening delimiter start.
    pub open_start: usize,
    /// Char index just past the opening delimiter.
    pub open_end: usize,
    /// Char index of the closing delimiter start.
    pub close_start: usize,
    /// Char index just past the closing delimiter.
    pub close_end: usize,
}

/// Find paired inline-marker spans in `text` (char indices, non-overlapping).
///
/// Recognised forms in priority order:
/// - `**bold**`
/// - `~~strike~~`
/// - `` `code` ``
/// - `*italic*`
/// - `[label](url)`
pub fn find_inline_marker_spans(text: &str) -> Vec<InlineMarkerSpan> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut spans = Vec::new();
    let mut i = 0usize;

    let find_seq = |start: usize, seq: &[char]| -> Option<usize> {
        let mut j = start;
        while j + seq.len() <= n {
            if &chars[j..j + seq.len()] == seq {
                return Some(j);
            }
            j += 1;
        }
        None
    };

    while i < n {
        // `**...**`
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(close) = find_seq(i + 2, &['*', '*']) {
                if close > i + 2 {
                    spans.push(InlineMarkerSpan {
                        open_start: i,
                        open_end: i + 2,
                        close_start: close,
                        close_end: close + 2,
                    });
                    i = close + 2;
                    continue;
                }
            }
        }
        // `~~...~~`
        if i + 1 < n && chars[i] == '~' && chars[i + 1] == '~' {
            if let Some(close) = find_seq(i + 2, &['~', '~']) {
                if close > i + 2 {
                    spans.push(InlineMarkerSpan {
                        open_start: i,
                        open_end: i + 2,
                        close_start: close,
                        close_end: close + 2,
                    });
                    i = close + 2;
                    continue;
                }
            }
        }
        // `` `...` ``
        if chars[i] == '`' {
            if let Some(close) = find_seq(i + 1, &['`']) {
                spans.push(InlineMarkerSpan {
                    open_start: i,
                    open_end: i + 1,
                    close_start: close,
                    close_end: close + 1,
                });
                i = close + 1;
                continue;
            }
        }
        // `*italic*` (single star, not `**`)
        if chars[i] == '*' && !(i + 1 < n && chars[i + 1] == '*') {
            let mut j = i + 1;
            let mut found = None;
            while j < n {
                if chars[j] == '*' {
                    if j + 1 < n && chars[j + 1] == '*' {
                        j += 2;
                        continue;
                    }
                    found = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(close) = found {
                spans.push(InlineMarkerSpan {
                    open_start: i,
                    open_end: i + 1,
                    close_start: close,
                    close_end: close + 1,
                });
                i = close + 1;
                continue;
            }
        }
        // `[label](url)`
        if chars[i] == '[' {
            if let Some(close_bracket) = find_seq(i + 1, &[']']) {
                if close_bracket + 1 < n && chars[close_bracket + 1] == '(' {
                    if let Some(close_paren) = find_seq(close_bracket + 2, &[')']) {
                        spans.push(InlineMarkerSpan {
                            open_start: i,
                            open_end: i + 1,
                            close_start: close_bracket,
                            close_end: close_paren + 1,
                        });
                        i = close_paren + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    spans
}

/// Whether `cursor` (char index) is inside the span including its delimiters.
fn cursor_in_span(span: &InlineMarkerSpan, cursor: usize) -> bool {
    cursor >= span.open_start && cursor <= span.close_end
}

/// Build a `LayoutJob` for formatted-block editing with inactive markers folded.
///
/// When `cursor` is `None` or falls inside a span, the span's delimiters are
/// painted normally (so the user can edit raw markdown). Otherwise markers are
/// painted transparent at near-zero size to collapse their width while keeping
/// character indices intact for egui's cursor handling.
#[allow(clippy::too_many_arguments)]
pub fn folded_inline_layout_job(
    text: &str,
    cursor: Option<usize>,
    font_size: f32,
    font_family: FontFamily,
    text_color: Color32,
    wrap_width: f32,
    leading: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let mut first_section = true;
    let spans = find_inline_marker_spans(text);
    let line_height = Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR);
    let normal = egui::text::TextFormat {
        font_id: FontId::new(font_size, font_family.clone()),
        color: text_color,
        line_height,
        ..Default::default()
    };
    let hidden = egui::text::TextFormat {
        font_id: FontId::new(0.01, font_family),
        color: Color32::TRANSPARENT,
        line_height,
        ..Default::default()
    };

    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut active_spans: Vec<InlineMarkerSpan> = match cursor {
        Some(c) => spans
            .iter()
            .copied()
            .filter(|s| !cursor_in_span(s, c))
            .collect(),
        None => Vec::new(),
    };
    if active_spans.is_empty() {
        job.append(text, take_leading(&mut first_section, leading), normal);
        return job;
    }
    active_spans.sort_by_key(|s| s.open_start);

    let mut pos = 0usize;
    let mut emit_normal = |job: &mut egui::text::LayoutJob, from: usize, to: usize| {
        if from < to {
            let seg: String = chars[from..to].iter().collect();
            let lead = take_leading(&mut first_section, leading);
            job.append(&seg, lead, normal.clone());
        }
    };
    for span in active_spans {
        if span.open_start < pos {
            continue;
        }
        emit_normal(&mut job, pos, span.open_start);
        // hidden opening delimiter
        let open: String = chars[span.open_start..span.open_end].iter().collect();
        let lead = take_leading(&mut first_section, leading);
        job.append(&open, lead, hidden.clone());
        // label/content between delimiters stays visible
        emit_normal(&mut job, span.open_end, span.close_start);
        // hidden closing delimiter
        let close: String = chars[span.close_start..span.close_end].iter().collect();
        let lead = take_leading(&mut first_section, leading);
        job.append(&close, lead, hidden.clone());
        pos = span.close_end;
    }
    emit_normal(&mut job, pos, n);
    job
}

/// Read the primary caret char index for `widget_id` from egui persisted state.
pub fn current_cursor_char(ui: &Ui, widget_id: egui::Id) -> Option<usize> {
    egui::text_edit::TextEditState::load(ui.ctx(), widget_id)
        .and_then(|state| state.cursor.char_range())
        .map(|range| range.primary.index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_bold_and_italic_spans() {
        let spans = find_inline_marker_spans("a **bold** b *it* c");
        assert_eq!(spans.len(), 2);
        assert_eq!((spans[0].open_start, spans[0].open_end), (2, 4));
        assert_eq!((spans[0].close_start, spans[0].close_end), (8, 10));
        assert_eq!((spans[1].open_start, spans[1].open_end), (13, 14));
    }

    #[test]
    fn finds_code_strike_and_link_spans() {
        let spans = find_inline_marker_spans("`code` ~~x~~ [l](u)");
        assert_eq!(spans.len(), 3);
        assert_eq!((spans[0].open_start, spans[0].close_end), (0, 6));
        assert_eq!((spans[1].open_start, spans[1].close_end), (7, 12));
        assert_eq!((spans[2].open_start, spans[2].close_end), (13, 19));
    }

    #[test]
    fn unclosed_markers_are_ignored() {
        assert!(find_inline_marker_spans("**unclosed").is_empty());
        assert!(find_inline_marker_spans("`no close").is_empty());
    }

    #[test]
    fn folded_job_preserves_total_char_count() {
        let job = folded_inline_layout_job(
            "a **b** c",
            Some(0),
            14.0,
            FontFamily::Proportional,
            Color32::WHITE,
            500.0,
            0.0,
        );
        let total: usize = job.text.chars().count();
        assert_eq!(total, "a **b** c".chars().count());
    }

    #[test]
    fn folded_job_shows_markers_when_cursor_inside() {
        let text = "a **b** c";
        let inside = folded_inline_layout_job(
            text,
            Some(4),
            14.0,
            FontFamily::Proportional,
            Color32::WHITE,
            500.0,
            0.0,
        );
        // All sections normal (single append)
        assert_eq!(inside.sections.len(), 1);
        let outside = folded_inline_layout_job(
            text,
            Some(0),
            14.0,
            FontFamily::Proportional,
            Color32::WHITE,
            500.0,
            0.0,
        );
        // Split into normal/hidden sections
        assert!(outside.sections.len() > 1);
    }
}
