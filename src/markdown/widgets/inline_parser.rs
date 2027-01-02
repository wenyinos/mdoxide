//! Inline markdown parsing, layout job building, and inline formatting helpers.

use crate::config::EditorFont;
use crate::fonts::get_rendered_styled_font_family;
use crate::markdown::parser::{MarkdownNode, MarkdownNodeType};
use eframe::egui::{self, Color32, FontFamily, FontId, Ui};

// ─────────────────────────────────────────────────────────────────────────────
// AST to Markdown Serialization
// ─────────────────────────────────────────────────────────────────────────────

/// Serialize inline content from a node's children.
pub(super) fn serialize_inline_content(node: &MarkdownNode) -> String {
    let mut output = String::new();
    for child in &node.children {
        output.push_str(&serialize_inline_node(child));
    }
    output
}

/// Serialize an inline node.
fn serialize_inline_node(node: &MarkdownNode) -> String {
    match &node.node_type {
        MarkdownNodeType::Text(text) => text.clone(),
        MarkdownNodeType::Code(code) => format!("`{}`", code),
        MarkdownNodeType::Emphasis => {
            let inner = serialize_inline_content(node);
            format!("*{}*", inner)
        }
        MarkdownNodeType::Strong => {
            let inner = serialize_inline_content(node);
            format!("**{}**", inner)
        }
        MarkdownNodeType::Strikethrough => {
            let inner = serialize_inline_content(node);
            format!("~~{}~~", inner)
        }
        MarkdownNodeType::Link { url, title } => {
            let inner = serialize_inline_content(node);
            if title.is_empty() {
                format!("[{}]({})", inner, url)
            } else {
                format!("[{}]({} \"{}\")", inner, url, title)
            }
        }
        MarkdownNodeType::Image {
            url,
            title,
            width: _,
        } => {
            let alt = serialize_inline_content(node);
            if title.is_empty() {
                format!("![{}]({})", alt, url)
            } else {
                format!("![{}]({} \"{}\")", alt, url, title)
            }
        }
        MarkdownNodeType::SoftBreak => " ".to_string(),
        MarkdownNodeType::LineBreak => "  \n".to_string(),
        MarkdownNodeType::HtmlInline(html) => html.clone(),
        MarkdownNodeType::Math { literal, display } => {
            if *display {
                format!("$${}$$", literal.trim())
            } else {
                format!("${}$", literal.trim())
            }
        }
        _ => node.text_content(),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Math-aware table cell layout
// ─────────────────────────────────────────────────────────────────────────────

/// One segment of raw table-cell text split into plain runs and math spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CellSpanKind {
    /// Literal text (displayed through the inline markdown parser).
    Text,
    /// Formula between `$...$` (inline) or `$$...$$` (display-math delimiters).
    Math { latex: String, display: bool },
}

/// A raw-text span and its classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CellSpan {
    /// Inclusive start char index into the raw cell text.
    pub raw_start: usize,
    /// Exclusive end char index into the raw cell text.
    pub raw_end: usize,
    pub kind: CellSpanKind,
}

/// Whether the raw table-cell text contains at least one math span.
pub(super) fn cell_contains_math(raw: &str) -> bool {
    parse_cell_spans(raw)
        .iter()
        .any(|span| matches!(span.kind, CellSpanKind::Math { .. }))
}

/// Split raw table-cell markdown into text and math spans.
///
/// Rules:
/// - `$$...$$` is parsed first (display delimiters; rendered inline within the cell).
/// - `$...$` requires a non-empty body; an escaped `\$` is literal.
/// - An unclosed `$` is consumed as plain text.
pub(super) fn parse_cell_spans(raw: &str) -> Vec<CellSpan> {
    let chars: Vec<char> = raw.chars().collect();
    let len = chars.len();
    let mut spans: Vec<CellSpan> = Vec::new();
    let mut text_start = 0usize;
    let mut i = 0usize;
    while i < len {
        if chars[i] == '\\' && i + 1 < len {
            i += 2;
            continue;
        }
        if chars[i] != '$' {
            i += 1;
            continue;
        }
        let is_double = i + 1 < len && chars[i + 1] == '$';
        let delim = if is_double { 2 } else { 1 };
        let body_start = i + delim;
        let mut found_close: Option<(usize, usize)> = None;
        let mut j = body_start;
        while j < len {
            if chars[j] == '\\' && j + 1 < len {
                j += 2;
                continue;
            }
            if chars[j] == '$' {
                let next_is_dollar = j + 1 < len && chars[j + 1] == '$';
                if is_double && next_is_dollar {
                    found_close = Some((j, 2));
                    break;
                }
                if !is_double && !next_is_dollar {
                    found_close = Some((j, 1));
                    break;
                }
            }
            j += 1;
        }
        let Some((close_pos, close_delim)) = found_close else {
            // Unclosed delimiter: treat literally.
            i += delim;
            continue;
        };
        let latex: String = chars[body_start..close_pos].iter().collect();
        if close_pos <= body_start || latex.trim().is_empty() {
            i = close_pos + close_delim;
            continue;
        }
        if text_start < i {
            spans.push(CellSpan {
                raw_start: text_start,
                raw_end: i,
                kind: CellSpanKind::Text,
            });
        }
        spans.push(CellSpan {
            raw_start: i,
            raw_end: close_pos + close_delim,
            kind: CellSpanKind::Math {
                latex: latex.trim().to_string(),
                display: is_double,
            },
        });
        i = close_pos + close_delim;
        text_start = i;
    }
    if text_start < len {
        spans.push(CellSpan {
            raw_start: text_start,
            raw_end: len,
            kind: CellSpanKind::Text,
        });
    }
    spans
}

/// One laid-out run inside a formula-aware table cell.
#[derive(Debug, Clone)]
enum CellLayoutItem {
    /// Plain text chunk positioned at `raw_start`, covering `chars` source chars.
    Text {
        text: String,
        width: f32,
        ascent: f32,
        raw_start: usize,
        chars: usize,
    },
    /// Formula texture (or fallback text) covering `raw_chars` source chars.
    Math {
        latex: String,
        display: bool,
        width: f32,
        ascent: f32,
        raw_start: usize,
        raw_chars: usize,
    },
}

/// A wrapped row in a formula-aware table cell.
#[derive(Debug, Clone)]
struct CellLayoutRow {
    items: Vec<CellLayoutItem>,
    width: f32,
    height: f32,
    max_ascent: f32,
}

struct CellLayoutInput<'a> {
    raw: &'a str,
    font_size: f32,
    editor_font: &'a EditorFont,
    text_color: Color32,
    code_bg: Color32,
    bold: bool,
    wrap_width: f32,
}

fn text_metrics(ui: &Ui, job: egui::text::LayoutJob) -> (f32, f32, f32) {
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let width = galley.size().x.max(0.0);
    let height = galley.size().y.max(1.0);
    let ascent = galley
        .rows
        .first()
        .and_then(|r| r.glyphs.first().map(|g| g.pos.y))
        .unwrap_or(height * 0.8);
    (width, height, ascent)
}

fn layout_math_cell(ui: &Ui, input: &CellLayoutInput<'_>) -> Vec<CellLayoutRow> {
    let spans = parse_cell_spans(input.raw);
    let base_line_h = input.font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR;
    let wrap_w = input.wrap_width.max(1.0);
    let mut rows: Vec<CellLayoutRow> = Vec::new();
    let mut cur = CellLayoutRow {
        items: Vec::new(),
        width: 0.0,
        height: 0.0,
        max_ascent: 0.0,
    };

    let flush = |rows: &mut Vec<CellLayoutRow>, cur: &mut CellLayoutRow| {
        if !cur.items.is_empty() {
            rows.push(std::mem::replace(
                cur,
                CellLayoutRow {
                    items: Vec::new(),
                    width: 0.0,
                    height: 0.0,
                    max_ascent: 0.0,
                },
            ));
            cur.width = 0.0;
            cur.height = 0.0;
            cur.max_ascent = 0.0;
        }
    };

    for span in &spans {
        match &span.kind {
            CellSpanKind::Math { latex, display } => {
                let image = crate::markdown::math_widget::math_image(
                    ui,
                    latex,
                    input.font_size,
                    input.text_color,
                );
                let (w, h, ascent) = match &image {
                    Some(img) => (
                        img.width.max(1.0),
                        img.height.max(1.0),
                        img.baseline_from_top.max(1.0),
                    ),
                    None => {
                        let fallback = if *display {
                            format!("$${latex}$$")
                        } else {
                            format!("${latex}$")
                        };
                        let job = table_cell_layout_job(
                            &fallback,
                            input.font_size,
                            input.editor_font,
                            input.text_color,
                            input.code_bg,
                            f32::INFINITY,
                            input.bold,
                        );
                        let (w, h, a) = text_metrics(ui, job);
                        (w, h.max(base_line_h), a)
                    }
                };
                if !cur.items.is_empty() && cur.width + w > wrap_w + 0.5 {
                    flush(&mut rows, &mut cur);
                }
                cur.width += w;
                cur.height = cur.height.max(h);
                cur.max_ascent = cur.max_ascent.max(ascent);
                cur.items.push(CellLayoutItem::Math {
                    latex: latex.clone(),
                    display: *display,
                    width: w,
                    ascent,
                    raw_start: span.raw_start,
                    raw_chars: span.raw_end.saturating_sub(span.raw_start),
                });
            }
            CellSpanKind::Text => {
                let chars: Vec<char> = input.raw.chars().collect();
                let ok = span.raw_end <= chars.len();
                if !ok {
                    continue;
                }
                let text_chars: Vec<char> = chars[span.raw_start..span.raw_end].to_vec();
                let mut pos = 0usize;
                while pos < text_chars.len() {
                    // Chunk = run up to (and including) next whitespace, or one char
                    // when wrapping is needed. This mirrors break_anywhere behavior
                    // while letting natural word groups stay together.
                    let mut end = pos + 1;
                    while end < text_chars.len() && !text_chars[end - 1].is_whitespace() {
                        end += 1;
                    }
                    let chunk: String = text_chars[pos..end].iter().collect();
                    let job = table_cell_layout_job(
                        &chunk,
                        input.font_size,
                        input.editor_font,
                        input.text_color,
                        input.code_bg,
                        f32::INFINITY,
                        input.bold,
                    );
                    let (w, h, ascent) = text_metrics(ui, job);
                    if !cur.items.is_empty() && cur.width + w > wrap_w + 0.5 {
                        flush(&mut rows, &mut cur);
                    }
                    // A single chunk wider than the row: split into per-character
                    // chunks so long unbroken tokens still wrap like break_anywhere.
                    if w > wrap_w && chunk.chars().count() > 1 {
                        for (idx, ch) in text_chars[pos..end].iter().enumerate() {
                            let single = ch.to_string();
                            let job = table_cell_layout_job(
                                &single,
                                input.font_size,
                                input.editor_font,
                                input.text_color,
                                input.code_bg,
                                f32::INFINITY,
                                input.bold,
                            );
                            let (sw, sh, sa) = text_metrics(ui, job);
                            if !cur.items.is_empty() && cur.width + sw > wrap_w + 0.5 {
                                flush(&mut rows, &mut cur);
                            }
                            cur.width += sw;
                            cur.height = cur.height.max(sh);
                            cur.max_ascent = cur.max_ascent.max(sa);
                            cur.items.push(CellLayoutItem::Text {
                                text: single,
                                width: sw,
                                ascent: sa,
                                raw_start: span.raw_start + pos + idx,
                                chars: 1,
                            });
                        }
                        pos = end;
                        continue;
                    }
                    let chars_len = end - pos;
                    cur.width += w;
                    cur.height = cur.height.max(h);
                    cur.max_ascent = cur.max_ascent.max(ascent);
                    cur.items.push(CellLayoutItem::Text {
                        text: chunk,
                        width: w,
                        ascent,
                        raw_start: span.raw_start + pos,
                        chars: chars_len,
                    });
                    pos = end;
                }
            }
        }
    }
    flush(&mut rows, &mut cur);
    if rows.is_empty() {
        rows.push(CellLayoutRow {
            items: Vec::new(),
            width: 0.0,
            height: base_line_h,
            max_ascent: base_line_h * 0.8,
        });
    }
    rows
}

/// Measure a formula-containing table cell at `wrap_width` -> `(width, height)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn measure_math_cell(
    ui: &Ui,
    raw: &str,
    font_size: f32,
    editor_font: &EditorFont,
    text_color: Color32,
    code_bg: Color32,
    wrap_width: f32,
    bold: bool,
) -> (f32, f32) {
    let input = CellLayoutInput {
        raw,
        font_size,
        editor_font,
        text_color,
        code_bg,
        bold,
        wrap_width,
    };
    let rows = layout_math_cell(ui, &input);
    let width = rows.iter().map(|r| r.width).fold(0.0_f32, f32::max);
    let fallback_line = font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR;
    let height = rows
        .iter()
        .map(|r| r.height)
        .sum::<f32>()
        .max(fallback_line);
    (width, height)
}

/// Paint a formula-containing table cell inside `cell_rect` (clipped).
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_math_cell(
    ui: &mut Ui,
    cell_rect: egui::Rect,
    raw: &str,
    font_size: f32,
    editor_font: &EditorFont,
    text_color: Color32,
    code_bg: Color32,
    wrap_width: f32,
    bold: bool,
) {
    let input = CellLayoutInput {
        raw,
        font_size,
        editor_font,
        text_color,
        code_bg,
        bold,
        wrap_width,
    };
    let rows = layout_math_cell(ui, &input);
    let base_line_h = font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR;
    let clip = ui.painter().with_clip_rect(cell_rect);
    let mut y = cell_rect.min.y;
    for row in &rows {
        let row_ascent = row.max_ascent.max(base_line_h * 0.8);
        let mut x = cell_rect.min.x;
        for item in &row.items {
            match item {
                CellLayoutItem::Math {
                    latex,
                    display,
                    width,
                    ascent,
                    ..
                } => {
                    if let Some(image) =
                        crate::markdown::math_widget::math_image(ui, latex, font_size, text_color)
                    {
                        let pad = (row_ascent - ascent).max(0.0);
                        let rect = egui::Rect::from_min_size(
                            egui::pos2(x, y + pad),
                            egui::vec2(image.width.max(1.0), image.height.max(1.0)),
                        );
                        clip.image(
                            image.texture.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        let fallback = if *display {
                            format!("$${latex}$$")
                        } else {
                            format!("${latex}$")
                        };
                        let job = table_cell_layout_job(
                            &fallback,
                            font_size,
                            editor_font,
                            text_color,
                            code_bg,
                            f32::INFINITY,
                            bold,
                        );
                        let galley = ui.fonts_mut(|f| f.layout_job(job));
                        let pad = (row_ascent - ascent).max(0.0);
                        clip.galley(egui::pos2(x, y + pad), galley, text_color);
                    }
                    x += *width;
                }
                CellLayoutItem::Text {
                    text,
                    width,
                    ascent,
                    ..
                } => {
                    let job = table_cell_layout_job(
                        text,
                        font_size,
                        editor_font,
                        text_color,
                        code_bg,
                        f32::INFINITY,
                        bold,
                    );
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    let pad = (row_ascent - ascent).max(0.0);
                    clip.galley(egui::pos2(x, y + pad), galley, text_color);
                    x += *width;
                }
            }
        }
        y += row.height;
        if y >= cell_rect.max.y {
            break;
        }
    }
}

/// Map a display-mode click in a formula-containing cell to a raw char index.
#[allow(clippy::too_many_arguments)]
pub(super) fn math_cell_raw_cursor_at_click(
    ui: &Ui,
    click_pos: egui::Pos2,
    cell_rect: egui::Rect,
    raw: &str,
    font_size: f32,
    editor_font: &EditorFont,
    inner_w: f32,
    bold: bool,
) -> usize {
    if raw.is_empty() {
        return 0;
    }
    let input = CellLayoutInput {
        raw,
        font_size,
        editor_font,
        text_color: Color32::PLACEHOLDER,
        code_bg: Color32::PLACEHOLDER,
        bold,
        wrap_width: inner_w,
    };
    let rows = layout_math_cell(ui, &input);
    let local_y = (click_pos.y - cell_rect.min.y).max(0.0);
    let local_x = (click_pos.x - cell_rect.min.x).max(0.0);
    let mut y = 0.0_f32;
    let mut row_idx = rows.len().saturating_sub(1);
    for (idx, row) in rows.iter().enumerate() {
        let row_h = row.height.max(1.0);
        if local_y < y + row_h {
            row_idx = idx;
            break;
        }
        y += row_h;
    }
    let row = &rows[row_idx];
    let mut x = 0.0_f32;
    let mut last_end = 0usize;
    for item in &row.items {
        let (w, raw_start, chars) = match item {
            CellLayoutItem::Math {
                width,
                raw_start,
                raw_chars,
                ..
            } => (*width, *raw_start, *raw_chars),
            CellLayoutItem::Text {
                width,
                raw_start,
                chars,
                ..
            } => (*width, *raw_start, *chars),
        };
        if local_x < x + w + 0.5 {
            let frac = if w > 0.5 {
                ((local_x - x) / w).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let offset = (frac * chars as f32).round() as usize;
            return (raw_start + offset.min(chars)).min(raw.chars().count());
        }
        x += w;
        last_end = raw_start + chars;
    }
    last_end.min(raw.chars().count())
}

/// Build an egui `LayoutJob` that renders inline markdown formatting
/// (bold, italic, strikethrough, inline code) from raw markdown text.
pub(crate) fn build_inline_markdown_layout_job(
    text: &str,
    font_size: f32,
    editor_font: &EditorFont,
    text_color: Color32,
    link_color: Color32,
    code_bg: Color32,
    wrap_width: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width;
    parse_inline_markdown(
        text,
        &mut job,
        false,
        false,
        false,
        font_size,
        editor_font,
        text_color,
        link_color,
        code_bg,
    );
    if job.sections.is_empty() {
        let family = get_rendered_styled_font_family(false, false, editor_font);
        job.append(
            text,
            0.0,
            egui::text::TextFormat {
                font_id: FontId::new(font_size, family),
                color: text_color,
                line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
                ..Default::default()
            },
        );
    }
    job
}

/// Build a LayoutJob for header cells (base bold, with inline formatting on top).
/// Map a display-mode click to a raw `cell.text` caret index (same galley as painted cell).
#[allow(clippy::too_many_arguments)]
pub(super) fn table_cell_raw_cursor_at_click(
    ui: &Ui,
    click_pos: egui::Pos2,
    cell_rect: egui::Rect,
    raw_text: &str,
    font_size: f32,
    editor_font: &EditorFont,
    text_color: Color32,
    code_bg: Color32,
    inner_w: f32,
    display_bold: bool,
) -> usize {
    if raw_text.is_empty() {
        return 0;
    }
    let job = table_cell_layout_job(
        raw_text,
        font_size,
        editor_font,
        text_color,
        code_bg,
        inner_w,
        display_bold,
    );
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let local_pos = egui::Vec2::new(click_pos.x - cell_rect.min.x, click_pos.y - cell_rect.min.y);
    let displayed_idx = galley.cursor_from_pos(local_pos).index;
    map_displayed_to_raw(displayed_idx, raw_text).min(raw_text.chars().count())
}

/// Maps a cursor position in displayed text (without formatting markers) to the
/// corresponding position in raw markdown text (with formatting markers).
/// Recognise the small inline HTML subset we render natively.
///
/// Returns `(consumed_bytes, is_line_break)` for `<kbd>`, `<sup>`, `<sub>`,
/// `<br>` and `<img>`. Other HTML is left untouched.
fn inline_html_tag(text: &str) -> Option<(usize, bool)> {
    if !text.starts_with('<') {
        return None;
    }
    let end = text.find('>')?;
    let tag = &text[1..end];
    let name = tag
        .trim_start_matches('/')
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .next()
        .unwrap_or("");
    let name = name.to_ascii_lowercase();
    let known = matches!(name.as_str(), "kbd" | "sup" | "sub" | "br" | "img");
    known.then_some((end + 1, name == "br"))
}

pub(crate) fn map_displayed_to_raw(displayed_idx: usize, raw_text: &str) -> usize {
    let chars: Vec<char> = raw_text.chars().collect();
    let mut raw_pos = 0;
    let mut displayed_pos = 0;

    while raw_pos < chars.len() {
        let remaining: String = chars[raw_pos..].iter().collect();

        // A backslash-escaped ASCII punctuation character renders as one visible
        // character, while occupying two raw characters.
        if chars[raw_pos] == '\\'
            && raw_pos + 1 < chars.len()
            && chars[raw_pos + 1].is_ascii_punctuation()
        {
            if displayed_pos >= displayed_idx {
                // Return the position of the backslash, not the escaped
                // punctuation: typing at the caret must never split the
                // `\` + punctuation pair.
                return raw_pos;
            }
            raw_pos += 2;
            displayed_pos += 1;
            continue;
        }

        if chars[raw_pos] == '<' {
            if let Some((consumed, is_break)) = inline_html_tag(&remaining) {
                if is_break {
                    if displayed_pos >= displayed_idx {
                        return raw_pos;
                    }
                    displayed_pos += 1;
                }
                raw_pos += consumed;
                continue;
            }
        }

        if remaining.starts_with("**") || remaining.starts_with("__") || remaining.starts_with("~~")
        {
            raw_pos += 2;
            continue;
        }

        if chars[raw_pos] == '[' && raw_pos + 1 < chars.len() && chars[raw_pos + 1] == '[' {
            // Wikilink: [[target]] or [[target|display]] — count only visible text.
            raw_pos += 2;
            let content_start = raw_pos;
            while raw_pos + 1 < chars.len() {
                if chars[raw_pos] == ']' && chars[raw_pos + 1] == ']' {
                    let content: String = chars[content_start..raw_pos].iter().collect();
                    let visible = content
                        .split_once('|')
                        .map(|(_, display)| display)
                        .unwrap_or(content.as_str());
                    for (byte_off, _) in visible.char_indices() {
                        if displayed_pos >= displayed_idx {
                            return content_start
                                + content
                                    .find('|')
                                    .map(|pipe| pipe + 1 + byte_off)
                                    .unwrap_or(byte_off);
                        }
                        displayed_pos += 1;
                    }
                    raw_pos += 2;
                    break;
                }
                raw_pos += 1;
            }
            continue;
        }

        if chars[raw_pos] == '[' {
            raw_pos += 1;
            continue;
        }

        if remaining.starts_with("](") {
            raw_pos += 2;
            let mut paren_depth = 1;
            while raw_pos < chars.len() && paren_depth > 0 {
                if chars[raw_pos] == '(' {
                    paren_depth += 1;
                } else if chars[raw_pos] == ')' {
                    paren_depth -= 1;
                }
                raw_pos += 1;
            }
            continue;
        }

        if chars[raw_pos] == '`' {
            raw_pos += 1;
            continue;
        }

        if (chars[raw_pos] == '*' || chars[raw_pos] == '_')
            && !remaining.starts_with("**")
            && !remaining.starts_with("__")
        {
            let prev_is_space = raw_pos == 0 || chars[raw_pos - 1].is_whitespace();
            let next_is_space = raw_pos + 1 >= chars.len() || chars[raw_pos + 1].is_whitespace();
            let next_is_same = raw_pos + 1 < chars.len() && chars[raw_pos + 1] == chars[raw_pos];

            if prev_is_space || next_is_space || !next_is_same {
                let marker = chars[raw_pos];
                let has_closing = chars[raw_pos + 1..].contains(&marker);
                if has_closing {
                    raw_pos += 1;
                    continue;
                }
            }
        }

        if displayed_pos >= displayed_idx {
            return raw_pos;
        }

        raw_pos += 1;
        displayed_pos += 1;
    }

    raw_pos
}

fn build_cell_layout_job_with_base_bold(
    text: &str,
    font_size: f32,
    editor_font: &EditorFont,
    text_color: Color32,
    code_bg: Color32,
    wrap_width: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width;
    parse_inline_markdown(
        text,
        &mut job,
        true,
        false,
        false,
        font_size,
        editor_font,
        text_color,
        text_color,
        code_bg,
    );
    if job.sections.is_empty() {
        let family = get_rendered_styled_font_family(true, false, editor_font);
        job.append(
            text,
            0.0,
            egui::text::TextFormat {
                font_id: FontId::new(font_size, family),
                color: text_color,
                line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
                ..Default::default()
            },
        );
    }
    job
}

/// Build the exact job used to paint a table cell.
///
/// Width/height measurement, painting, and click-to-caret mapping all go
/// through this function so wrapping and row heights stay consistent.
pub(super) fn table_cell_layout_job(
    text: &str,
    font_size: f32,
    editor_font: &EditorFont,
    text_color: Color32,
    code_bg: Color32,
    wrap_width: f32,
    bold: bool,
) -> egui::text::LayoutJob {
    let mut job = if bold {
        build_cell_layout_job_with_base_bold(
            text,
            font_size,
            editor_font,
            text_color,
            code_bg,
            wrap_width,
        )
    } else {
        build_inline_markdown_layout_job(
            text,
            font_size,
            editor_font,
            text_color,
            text_color,
            code_bg,
            wrap_width,
        )
    };
    // Prices, URLs and other unbroken tokens would otherwise overflow the cell
    // and get clipped by the table frame.
    job.wrap.break_anywhere = true;
    job.wrap.max_width = wrap_width;
    job
}

/// Parse `[text](url)` at the start of `s`; returns link text and bytes consumed.
fn parse_markdown_link_span(s: &str) -> Option<(&str, usize)> {
    if s.starts_with("[[") || !s.starts_with('[') {
        return None;
    }
    let rest = &s[1..];
    let close_bracket = find_unescaped_closing_bracket(rest)?;
    if !rest[close_bracket..].starts_with("](") {
        return None;
    }
    let link_text = &rest[..close_bracket];
    let url = &rest[close_bracket + 2..];
    let mut depth = 1usize;
    for (idx, ch) in url.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let consumed = 1 + close_bracket + 2 + idx + ch.len_utf8();
                    return Some((link_text, consumed));
                }
            }
            _ => {}
        }
    }
    None
}

/// Find the byte index of the first `]` not preceded by an odd number of
/// backslashes.
fn find_unescaped_closing_bracket(s: &str) -> Option<usize> {
    let mut chars = s.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch == '\\' {
            // Skip the escaped character, if any.
            chars.next();
            continue;
        }
        if ch == ']' {
            return Some(idx);
        }
    }
    None
}

/// Remove CommonMark backslash escapes before ASCII punctuation, e.g.
/// `a \* b` -> `a * b`. Backslashes before non-punctuation are kept.
fn unescape_ascii_punctuation(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if next.is_ascii_punctuation() {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

/// Parse `[[target]]` / `[[target|display]]`; returns visible text and bytes consumed.
fn parse_wikilink_span(s: &str) -> Option<(&str, usize)> {
    if !s.starts_with("[[") {
        return None;
    }
    let inner = &s[2..];
    let close = inner.find("]]")?;
    let content = &inner[..close];
    let visible = content
        .split_once('|')
        .map(|(_, display)| display)
        .unwrap_or(content);
    Some((visible, 2 + close + 2))
}

#[allow(clippy::too_many_arguments)]
fn append_link_span(
    job: &mut egui::text::LayoutJob,
    text: &str,
    bold: bool,
    italic: bool,
    strike: bool,
    font_size: f32,
    editor_font: &EditorFont,
    link_color: Color32,
) {
    if text.is_empty() {
        return;
    }
    let text = unescape_ascii_punctuation(text);
    let family = get_rendered_styled_font_family(bold, italic, editor_font);
    let mut fmt = egui::text::TextFormat {
        font_id: FontId::new(font_size, family),
        color: link_color,
        underline: egui::Stroke::new(1.0, link_color),
        line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
        ..Default::default()
    };
    if italic {
        fmt.italics = true;
    }
    if strike {
        fmt.strikethrough = egui::Stroke::new(1.0, link_color);
    }
    job.append(&text, 0.0, fmt);
}

/// Recursively parse inline markdown and append formatted sections to a LayoutJob.
#[allow(clippy::too_many_arguments)]
fn parse_inline_markdown(
    text: &str,
    job: &mut egui::text::LayoutJob,
    bold: bool,
    italic: bool,
    strike: bool,
    font_size: f32,
    editor_font: &EditorFont,
    text_color: Color32,
    link_color: Color32,
    code_bg: Color32,
) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut plain_start = 0;

    while i < len {
        // CommonMark backslash escapes: `\*` displays a literal `*` and must not
        // participate in delimiter matching.
        if bytes[i] == b'\\' && i + 1 < len && bytes[i + 1].is_ascii_punctuation() {
            flush_plain(
                text,
                plain_start,
                i,
                job,
                bold,
                italic,
                strike,
                font_size,
                editor_font,
                text_color,
            );
            let family = get_rendered_styled_font_family(bold, italic, editor_font);
            let mut fmt = egui::text::TextFormat {
                font_id: FontId::new(font_size, family),
                color: text_color,
                line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
                ..Default::default()
            };
            if italic {
                fmt.italics = true;
            }
            if strike {
                fmt.strikethrough = egui::Stroke::new(1.0, text_color);
            }
            job.append(&text[i + 1..i + 2], 0.0, fmt);
            i += 2;
            plain_start = i;
            continue;
        }

        if bytes[i] == b'<' {
            if let Some((consumed, is_break)) = inline_html_tag(&text[i..]) {
                flush_plain(
                    text,
                    plain_start,
                    i,
                    job,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                );
                if is_break {
                    let family = get_rendered_styled_font_family(bold, italic, editor_font);
                    let mut fmt = egui::text::TextFormat {
                        font_id: FontId::new(font_size, family),
                        color: text_color,
                        line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
                        ..Default::default()
                    };
                    if italic {
                        fmt.italics = true;
                    }
                    if strike {
                        fmt.strikethrough = egui::Stroke::new(1.0, text_color);
                    }
                    job.append("\n", 0.0, fmt);
                }
                i += consumed;
                plain_start = i;
                continue;
            }
        }

        if i + 1 < len && bytes[i] == b'[' && bytes[i + 1] == b'[' {
            if let Some((visible, consumed)) = parse_wikilink_span(&text[i..]) {
                flush_plain(
                    text,
                    plain_start,
                    i,
                    job,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                );
                append_link_span(
                    job,
                    visible,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    link_color,
                );
                i += consumed;
                plain_start = i;
                continue;
            }
        } else if bytes[i] == b'[' {
            if let Some((link_text, consumed)) = parse_markdown_link_span(&text[i..]) {
                flush_plain(
                    text,
                    plain_start,
                    i,
                    job,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                );
                append_link_span(
                    job,
                    link_text,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    link_color,
                );
                i += consumed;
                plain_start = i;
                continue;
            }
        }

        if i + 2 < len && bytes[i] == b'*' && bytes[i + 1] == b'*' && bytes[i + 2] == b'*' {
            // *** bold+italic delimiter (must be checked before **)
            if let Some(close) = find_closing_delimiter(&text[i + 3..], "***") {
                flush_plain(
                    text,
                    plain_start,
                    i,
                    job,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                );
                parse_inline_markdown(
                    &text[i + 3..i + 3 + close],
                    job,
                    !bold,
                    !italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                    link_color,
                    code_bg,
                );
                i = i + 3 + close + 3;
                plain_start = i;
            } else {
                i += 3;
            }
        } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'*' {
            // ** bold delimiter
            if let Some(close) = find_closing_delimiter(&text[i + 2..], "**") {
                flush_plain(
                    text,
                    plain_start,
                    i,
                    job,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                );
                parse_inline_markdown(
                    &text[i + 2..i + 2 + close],
                    job,
                    !bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                    link_color,
                    code_bg,
                );
                i = i + 2 + close + 2;
                plain_start = i;
            } else {
                i += 2;
            }
        } else if i + 1 < len && bytes[i] == b'~' && bytes[i + 1] == b'~' {
            // ~~ strikethrough delimiter
            if let Some(close) = find_closing_delimiter(&text[i + 2..], "~~") {
                flush_plain(
                    text,
                    plain_start,
                    i,
                    job,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                );
                parse_inline_markdown(
                    &text[i + 2..i + 2 + close],
                    job,
                    bold,
                    italic,
                    !strike,
                    font_size,
                    editor_font,
                    text_color,
                    link_color,
                    code_bg,
                );
                i = i + 2 + close + 2;
                plain_start = i;
            } else {
                i += 2;
            }
        } else if bytes[i] == b'`' {
            // Inline code (no nesting)
            if let Some(close) = find_closing_delimiter(&text[i + 1..], "`") {
                flush_plain(
                    text,
                    plain_start,
                    i,
                    job,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                );
                let code_text = &text[i + 1..i + 1 + close];
                job.append(
                    code_text,
                    0.0,
                    egui::text::TextFormat {
                        font_id: FontId::new(font_size * 0.9, FontFamily::Monospace),
                        color: text_color,
                        background: code_bg,
                        line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
                        ..Default::default()
                    },
                );
                i = i + 1 + close + 1;
                plain_start = i;
            } else {
                i += 1;
            }
        } else if bytes[i] == b'*' && (i + 1 >= len || bytes[i + 1] != b'*') {
            // * italic delimiter (but not **)
            if let Some(close) = find_closing_single_star(&text[i + 1..]) {
                flush_plain(
                    text,
                    plain_start,
                    i,
                    job,
                    bold,
                    italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                );
                parse_inline_markdown(
                    &text[i + 1..i + 1 + close],
                    job,
                    bold,
                    !italic,
                    strike,
                    font_size,
                    editor_font,
                    text_color,
                    link_color,
                    code_bg,
                );
                i = i + 1 + close + 1;
                plain_start = i;
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }

    flush_plain(
        text,
        plain_start,
        len,
        job,
        bold,
        italic,
        strike,
        font_size,
        editor_font,
        text_color,
    );
}

/// Flush accumulated plain text as a formatted LayoutJob section.
#[allow(clippy::too_many_arguments)]
fn flush_plain(
    text: &str,
    start: usize,
    end: usize,
    job: &mut egui::text::LayoutJob,
    bold: bool,
    italic: bool,
    strike: bool,
    font_size: f32,
    editor_font: &EditorFont,
    text_color: Color32,
) {
    if start >= end {
        return;
    }
    let slice = &text[start..end];
    if slice.is_empty() {
        return;
    }
    let family = get_rendered_styled_font_family(bold, italic, editor_font);
    let mut fmt = egui::text::TextFormat {
        font_id: FontId::new(font_size, family),
        color: text_color,
        line_height: Some(font_size * crate::markdown::RENDERED_LINE_HEIGHT_FACTOR),
        ..Default::default()
    };
    if italic {
        fmt.italics = true;
    }
    if strike {
        fmt.strikethrough = egui::Stroke::new(1.0, text_color);
    }
    job.append(slice, 0.0, fmt);
}

/// True when the byte at `index` is preceded by an odd number of backslashes.
fn is_escaped(text: &str, index: usize) -> bool {
    let bytes = text.as_bytes();
    let mut backslashes = 0;
    let mut i = index;
    while i > 0 && bytes[i - 1] == b'\\' {
        backslashes += 1;
        i -= 1;
    }
    backslashes % 2 == 1
}

/// Find the position of a closing delimiter in `text`, returning the byte offset
/// of the start of the delimiter (i.e., the length of content before it).
fn find_closing_delimiter(text: &str, delimiter: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let needle = delimiter.as_bytes();
    if needle.is_empty() {
        return None;
    }
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle && !is_escaped(text, i) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Find a closing single `*` that is not part of `**` and is not escaped.
fn find_closing_single_star(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'*' && !is_escaped(text, i) {
            if i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                i += 2; // skip **
            } else {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

// ─────────────────────────────────────────────────────────────────────────────
// Inline Formatting Helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Format text as bold markdown.
pub fn format_bold(text: &str) -> String {
    format!("**{}**", text)
}

/// Format text as italic markdown.
pub fn format_italic(text: &str) -> String {
    format!("*{}*", text)
}

/// Format text as strikethrough markdown.
pub fn format_strikethrough(text: &str) -> String {
    format!("~~{}~~", text)
}

/// Format inline code markdown.
pub fn format_inline_code(text: &str) -> String {
    format!("`{}`", text)
}

/// Check if text is wrapped in bold delimiters.
pub fn is_bold(text: &str) -> bool {
    text.starts_with("**") && text.ends_with("**") && text.len() > 4
}

/// Check if text is wrapped in italic delimiters.
pub fn is_italic(text: &str) -> bool {
    (text.starts_with('*') && text.ends_with('*') && !text.starts_with("**") && text.len() > 2)
        || (text.starts_with('_')
            && text.ends_with('_')
            && !text.starts_with("__")
            && text.len() > 2)
}

/// Remove bold delimiters from text.
pub fn unwrap_bold(text: &str) -> &str {
    if is_bold(text) {
        &text[2..text.len() - 2]
    } else {
        text
    }
}

/// Remove italic delimiters from text.
pub fn unwrap_italic(text: &str) -> &str {
    if is_italic(text) {
        &text[1..text.len() - 1]
    } else {
        text
    }
}

/// Toggle bold formatting on text (add if not bold, remove if bold).
pub fn toggle_bold(text: &str) -> String {
    if is_bold(text) {
        unwrap_bold(text).to_string()
    } else {
        format_bold(text)
    }
}

/// Toggle italic formatting on text (add if not italic, remove if italic).
pub fn toggle_italic(text: &str) -> String {
    if is_italic(text) {
        unwrap_italic(text).to_string()
    } else {
        format_italic(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_bold() {
        assert_eq!(format_bold("text"), "**text**");
    }

    #[test]
    fn test_format_italic() {
        assert_eq!(format_italic("text"), "*text*");
    }

    #[test]
    fn test_format_strikethrough() {
        assert_eq!(format_strikethrough("text"), "~~text~~");
    }

    #[test]
    fn test_format_inline_code() {
        assert_eq!(format_inline_code("code"), "`code`");
    }

    #[test]
    fn test_is_bold() {
        assert!(is_bold("**bold**"));
        assert!(is_bold("**bold text**"));
        assert!(!is_bold("*italic*"));
        assert!(!is_bold("plain text"));
        assert!(!is_bold("****")); // Too short
        assert!(!is_bold("**")); // Too short
    }

    #[test]
    fn test_is_italic() {
        assert!(is_italic("*italic*"));
        assert!(is_italic("_italic_"));
        assert!(!is_italic("**bold**"));
        assert!(!is_italic("plain text"));
        assert!(!is_italic("*")); // Too short
        assert!(!is_italic("__bold__")); // Double underscore is bold, not italic
    }

    #[test]
    fn test_unwrap_bold() {
        assert_eq!(unwrap_bold("**bold**"), "bold");
        assert_eq!(unwrap_bold("**bold text**"), "bold text");
        assert_eq!(unwrap_bold("plain text"), "plain text"); // No change if not bold
    }

    #[test]
    fn test_unwrap_italic() {
        assert_eq!(unwrap_italic("*italic*"), "italic");
        assert_eq!(unwrap_italic("_italic_"), "italic");
        assert_eq!(unwrap_italic("plain text"), "plain text"); // No change if not italic
    }

    #[test]
    fn test_toggle_bold() {
        assert_eq!(toggle_bold("text"), "**text**");
        assert_eq!(toggle_bold("**text**"), "text");
    }

    #[test]
    fn test_toggle_italic() {
        assert_eq!(toggle_italic("text"), "*text*");
        assert_eq!(toggle_italic("*text*"), "text");
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Code Block Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_parse_cell_spans_math_and_text() {
        let spans = parse_cell_spans(r"Area $x^2$ and $$\frac{a}{b}$$ end");
        assert_eq!(spans.len(), 5);
        assert_eq!(spans[0].kind, CellSpanKind::Text);
        assert_eq!(spans[1].raw_start, 5);
        assert_eq!(spans[1].raw_end, 10);
        assert_eq!(
            spans[1].kind,
            CellSpanKind::Math {
                latex: "x^2".to_string(),
                display: false
            }
        );
        assert_eq!(
            spans[3].kind,
            CellSpanKind::Math {
                latex: r"\frac{a}{b}".to_string(),
                display: true
            }
        );
    }

    #[test]
    fn test_parse_cell_spans_handles_unclosed_and_escaped() {
        assert!(parse_cell_spans("plain text")
            .iter()
            .all(|s| s.kind == CellSpanKind::Text));
        assert!(!cell_contains_math(r"price \$5"));
        assert!(!cell_contains_math("unclosed $x"));
        assert!(cell_contains_math("$x$"));
        let spans = parse_cell_spans("$a$ b $c$");
        let math_count = spans
            .iter()
            .filter(|s| matches!(s.kind, CellSpanKind::Math { .. }))
            .count();
        assert_eq!(math_count, 2);
    }

    #[test]
    fn test_map_displayed_to_raw_skips_inline_html_tags() {
        let raw = "<kbd>Ctrl</kbd>+C";
        assert_eq!(map_displayed_to_raw(0, raw), 5);
        assert_eq!(map_displayed_to_raw(4, raw), 15);
        // <br> occupies one displayed character.
        assert_eq!(map_displayed_to_raw(1, "a<br>b"), 1);
        assert_eq!(map_displayed_to_raw(2, "a<br>b"), 5);
    }

    #[test]
    fn map_displayed_to_raw_never_splits_escape_pair() {
        let raw = r"\*不是斜体\*";
        // Visible characters are `* 不 是 斜 体 *` (6 chars, 8 raw chars).
        // A caret at the left edge of each visible `*` must land before the
        // backslash, never between `\` and the escaped punctuation.
        assert_eq!(map_displayed_to_raw(0, raw), 0);
        assert_eq!(map_displayed_to_raw(5, raw), 6);
        // Carets between visible characters map past the whole escape pair.
        assert_eq!(map_displayed_to_raw(1, raw), 2);
        assert_eq!(map_displayed_to_raw(2, raw), 3);
        // End of text maps to end of raw.
        assert_eq!(map_displayed_to_raw(6, raw), 8);
    }

    #[test]
    fn preview_backslash_escapes_are_literal() {
        let font = EditorFont::default();
        let job = build_inline_markdown_layout_job(
            r"\*不是斜体\*",
            14.0,
            &font,
            Color32::WHITE,
            Color32::BLUE,
            Color32::DARK_GRAY,
            500.0,
        );
        assert_eq!(job.text, "*不是斜体*");
        assert!(!job.sections.iter().any(|section| section.format.italics));

        let unclosed = build_inline_markdown_layout_job(
            r"\*hello",
            14.0,
            &font,
            Color32::WHITE,
            Color32::BLUE,
            Color32::DARK_GRAY,
            500.0,
        );
        assert_eq!(unclosed.text, "*hello");
    }

    #[test]
    fn link_label_backslash_escapes_are_literal() {
        let font = EditorFont::default();
        let job = build_inline_markdown_layout_job(
            r"[a \* b](https://example.com)",
            14.0,
            &font,
            Color32::WHITE,
            Color32::BLUE,
            Color32::DARK_GRAY,
            500.0,
        );
        assert_eq!(job.text, "a * b");
    }

    #[test]
    fn table_data_from_real_markdown_preserves_math_delimiters() {
        use crate::markdown::widgets::table::TableData;
        let doc = crate::markdown::parser::parse_markdown(
            "| 公式列 | 混合列 |\n| --- | --- |\n| $E=mc^2$ | $a+b$ **粗体** |\n",
        )
        .expect("parse table");
        let table_node = doc
            .root
            .children
            .iter()
            .find(|n| matches!(n.node_type, MarkdownNodeType::Table { .. }))
            .expect("table node");
        let data = TableData::from_node(table_node);
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.rows[1][0].text, "$E=mc^2$");
        assert!(cell_contains_math(&data.rows[1][0].text));
        assert!(cell_contains_math(&data.rows[1][1].text));
        let spans = parse_cell_spans(&data.rows[1][1].text);
        assert!(spans
            .iter()
            .any(|s| matches!(&s.kind, CellSpanKind::Math { latex, .. } if latex == "a+b")));
    }
}
