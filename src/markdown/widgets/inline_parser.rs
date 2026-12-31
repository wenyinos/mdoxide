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
        _ => node.text_content(),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Inline Markdown → LayoutJob (for table cell rich-text display)
// ─────────────────────────────────────────────────────────────────────────────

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
    let close_bracket = rest.find(']')?;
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
    job.append(text, 0.0, fmt);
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

/// Find the position of a closing delimiter in `text`, returning the byte offset
/// of the start of the delimiter (i.e., the length of content before it).
fn find_closing_delimiter(text: &str, delimiter: &str) -> Option<usize> {
    text.find(delimiter)
}

/// Find a closing single `*` that is not part of `**`.
fn find_closing_single_star(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'*' {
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
    fn test_map_displayed_to_raw_skips_inline_html_tags() {
        let raw = "<kbd>Ctrl</kbd>+C";
        assert_eq!(map_displayed_to_raw(0, raw), 5);
        assert_eq!(map_displayed_to_raw(4, raw), 15);
        // <br> occupies one displayed character.
        assert_eq!(map_displayed_to_raw(1, "a<br>b"), 1);
        assert_eq!(map_displayed_to_raw(2, "a<br>b"), 5);
    }
}
