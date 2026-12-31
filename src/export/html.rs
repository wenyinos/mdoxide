//! HTML Export Generation
//!
//! Themed standalone HTML via comrak, custom syntax highlighting (syntect / two-face),
//! optional Mermaid flowchart SVG, and image/link post-processing.

// Allow dead code for export API surface
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use comrak::adapters::SyntaxHighlighterAdapter;
use comrak::{markdown_to_html_with_plugins, Options, Plugins};
use regex::Regex;
use syntect::easy::HighlightLines;
use syntect::highlighting::Color as SyntectColor;
use syntect::html::{append_highlighted_html_for_styled_line, IncludeBackground};
use syntect::util::LinesWithEndings;

use crate::config::ParagraphIndent;
use crate::export::flowchart_svg::try_flowchart_svg_snippet;
use crate::export::html_options::HtmlExportOptions;
use crate::markdown::mermaid::FlowchartColors;
use crate::markdown::syntax::get_highlighter;
use crate::markdown::toc::{extract_toc_headings, TocOptions};
use crate::markdown::{detect_mermaid_diagram_type, MermaidDiagramType};
use crate::theme::ThemeColors;

// ─────────────────────────────────────────────────────────────────────────────
// Errors
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum HtmlExportError {
    IoError(std::io::Error),
    ConversionError(String),
}

impl std::fmt::Display for HtmlExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HtmlExportError::IoError(e) => write!(f, "IO error: {}", e),
            HtmlExportError::ConversionError(msg) => write!(f, "Conversion error: {}", msg),
        }
    }
}

impl std::error::Error for HtmlExportError {}

impl From<std::io::Error> for HtmlExportError {
    fn from(err: std::io::Error) -> Self {
        HtmlExportError::IoError(err)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Theme resolution for export
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum HtmlThemeResolution {
    Single(ThemeColors),
    Auto {
        light: ThemeColors,
        dark: ThemeColors,
    },
}

/// Resolve editor / accent into export theme colors.
pub fn resolve_html_theme_for_export(
    choice: crate::export::HtmlExportThemeChoice,
    theme_mgr: &crate::theme::ThemeManager,
    accent_rgb: [u8; 3],
    ctx: &eframe::egui::Context,
) -> HtmlThemeResolution {
    let accent = eframe::egui::Color32::from_rgb(accent_rgb[0], accent_rgb[1], accent_rgb[2]);
    match choice {
        crate::export::HtmlExportThemeChoice::FollowEditor => {
            HtmlThemeResolution::Single(theme_mgr.colors(ctx))
        }
        crate::export::HtmlExportThemeChoice::Light => {
            let mut c = ThemeColors::light();
            c.apply_user_accent(accent);
            HtmlThemeResolution::Single(c)
        }
        crate::export::HtmlExportThemeChoice::Dark => {
            let mut c = ThemeColors::dark();
            c.apply_user_accent(accent);
            HtmlThemeResolution::Single(c)
        }
        crate::export::HtmlExportThemeChoice::Auto => {
            let mut light = ThemeColors::light();
            light.apply_user_accent(accent);
            let mut dark = ThemeColors::dark();
            dark.apply_user_accent(accent);
            HtmlThemeResolution::Auto { light, dark }
        }
    }
}

pub fn syntax_dark_mode_for_export(
    choice: crate::export::HtmlExportThemeChoice,
    theme_mgr: &crate::theme::ThemeManager,
    ctx: &eframe::egui::Context,
) -> bool {
    match choice {
        crate::export::HtmlExportThemeChoice::FollowEditor => theme_mgr.is_dark(ctx),
        crate::export::HtmlExportThemeChoice::Light => false,
        crate::export::HtmlExportThemeChoice::Dark => true,
        crate::export::HtmlExportThemeChoice::Auto => ctx.global_style().visuals.dark_mode,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Comrak syntax adapter (inline syntect HTML)
// ─────────────────────────────────────────────────────────────────────────────

struct MDOxideHtmlHighlighter<'a> {
    theme_name: &'a str,
    dark_mode: bool,
}

impl SyntaxHighlighterAdapter for MDOxideHtmlHighlighter<'_> {
    fn write_highlighted(
        &self,
        output: &mut dyn Write,
        lang: Option<&str>,
        code: &str,
    ) -> io::Result<()> {
        let hi = get_highlighter();
        let theme = hi.get_theme_by_name_or_mode(self.theme_name, self.dark_mode);
        let lang = lang.unwrap_or("text");
        let syntax = hi
            .find_syntax_for_language(lang)
            .unwrap_or_else(|| hi.syntax_set().find_syntax_plain_text());
        let mut hl = HighlightLines::new(syntax, theme);
        let bg = theme.settings.background.unwrap_or(SyntectColor {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        });
        for line in LinesWithEndings::from(code) {
            match hl.highlight_line(line, hi.syntax_set()) {
                Ok(regions) => {
                    let mut line_html = String::new();
                    append_highlighted_html_for_styled_line(
                        &regions[..],
                        IncludeBackground::IfDifferent(bg),
                        &mut line_html,
                    )
                    .map_err(|e| io::Error::other(e))?;
                    output.write_all(line_html.as_bytes())?;
                }
                Err(_) => {
                    output.write_all(html_escape(line).as_bytes())?;
                }
            }
        }
        Ok(())
    }

    fn write_pre_tag(
        &self,
        output: &mut dyn Write,
        attributes: HashMap<String, String>,
    ) -> io::Result<()> {
        let hi = get_highlighter();
        let theme = hi.get_theme_by_name_or_mode(self.theme_name, self.dark_mode);
        let colour = theme.settings.background.unwrap_or(SyntectColor {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        });
        let bg_style = format!(
            "background-color:#{:02x}{:02x}{:02x};",
            colour.r, colour.g, colour.b
        );
        let mut pairs: Vec<(String, String)> = attributes.into_iter().collect();
        let mut merged = bg_style;
        if let Some(pos) = pairs.iter().position(|(k, _)| k == "style") {
            let (_, existing) = pairs.swap_remove(pos);
            merged = format!("{existing}{merged}");
        }
        pairs.push(("style".to_string(), merged));
        comrak::html::write_opening_tag(
            output,
            "pre",
            pairs.iter().map(|(a, b)| (a.as_str(), b.as_str())),
        )
    }

    fn write_code_tag(
        &self,
        output: &mut dyn Write,
        attributes: HashMap<String, String>,
    ) -> io::Result<()> {
        comrak::html::write_opening_tag(
            output,
            "code",
            attributes.iter().map(|(a, b)| (a.as_str(), b.as_str())),
        )
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Mermaid fences
// ─────────────────────────────────────────────────────────────────────────────

static MERMAID_FENCE: OnceLock<Regex> = OnceLock::new();

/// Prefix for trusted-component placeholder tokens. The prefix is chosen so it
/// does not occur in the source document, making token injection unambiguous.
fn trusted_token_prefix(markdown: &str) -> String {
    let mut prefix = "MDOXIDETRUSTEDTOKEN".to_string();
    while markdown.contains(&prefix) {
        prefix.push('Z');
    }
    prefix
}

fn trusted_token(prefix: &str, kind: &str, idx: usize) -> String {
    format!("{prefix}{kind}{idx}END")
}

fn extract_mermaid_fences(markdown: &str, prefix: &str) -> (String, Vec<String>) {
    let re = MERMAID_FENCE.get_or_init(|| {
        Regex::new(r"(?s)```mermaid[ \t]*\r?\n(.*?)```").expect("mermaid fence regex")
    });
    let mut out = String::new();
    let mut blocks: Vec<String> = Vec::new();
    let mut last = 0usize;
    for cap in re.captures_iter(markdown) {
        let whole = cap.get(0).unwrap();
        out.push_str(&markdown[last..whole.start()]);
        let idx = blocks.len();
        blocks.push(cap.get(1).unwrap().as_str().to_string());
        let token = trusted_token(prefix, "MERMAID", idx);
        out.push_str(&format!("\n\n{token}\n\n"));
        last = whole.end();
    }
    out.push_str(&markdown[last..]);
    (out, blocks)
}

// ─────────────────────────────────────────────────────────────────────────────
// Math spans
// ─────────────────────────────────────────────────────────────────────────────

/// Render one formula to a self-contained `<img>` (or block wrapper).
fn render_math_for_html(latex: &str, display: bool) -> Option<String> {
    const DPR: f32 = 2.0;
    const FONT_SIZE: f32 = 16.0;
    let png =
        crate::markdown::math_render::render_latex_png(latex, FONT_SIZE, [33, 37, 41], DPR).ok()?;
    let (_, height) = crate::export::png_dimensions(&png)?;
    let b64 = base64_std_encode(&png);
    let alt = html_escape(latex.trim());
    if display {
        Some(format!(
            r#"<div class="mdoxide-math-block"><img src="data:image/png;base64,{b64}" alt="{alt}"></div>"#
        ))
    } else {
        let css_height = height as f32 / DPR;
        Some(format!(
            r#"<img class="mdoxide-math-inline" src="data:image/png;base64,{b64}" alt="{alt}" style="height:{css_height:.1}px;vertical-align:middle">"#
        ))
    }
}

/// Replace `$...$` and `$$...$$` spans with trusted placeholder tokens,
/// recording the rendered image HTML in `trusted` for later injection.
///
/// Fenced code blocks and inline code are copied verbatim. If RaTeX cannot
/// parse a span, the original TeX is kept so the export never fails.
fn replace_math_with_images(
    markdown: &str,
    prefix: &str,
    trusted: &mut Vec<(String, String)>,
) -> String {
    let chars: Vec<char> = markdown.chars().collect();
    let mut out = String::with_capacity(markdown.len());
    let mut i = 0;
    let mut in_fence = false;
    let mut in_inline_code = false;
    let mut at_line_start = true;

    while i < chars.len() {
        let c = chars[i];

        // Fences toggle only at the start of a line. Copy the whole marker
        // line so its backticks are not mistaken for inline code.
        if at_line_start && !in_inline_code {
            let mut j = i;
            while j < chars.len() && matches!(chars[j], ' ' | '\t') {
                j += 1;
            }
            let is_fence = j + 2 < chars.len()
                && ((chars[j] == '`' && chars[j + 1] == '`' && chars[j + 2] == '`')
                    || (chars[j] == '~' && chars[j + 1] == '~' && chars[j + 2] == '~'));
            if is_fence {
                in_fence = !in_fence;
                while i < chars.len() {
                    let ch = chars[i];
                    out.push(ch);
                    i += 1;
                    if ch == '\n' {
                        break;
                    }
                }
                at_line_start = true;
                continue;
            }
        }
        at_line_start = false;

        if in_fence {
            out.push(c);
            if c == '\n' {
                at_line_start = true;
            }
            i += 1;
            continue;
        }

        if c == '`' {
            in_inline_code = !in_inline_code;
            out.push(c);
            i += 1;
            continue;
        }
        if in_inline_code {
            out.push(c);
            if c == '\n' {
                at_line_start = true;
            }
            i += 1;
            continue;
        }

        // Skip Markdown link/image destination `](...)` (URL and optional title)
        // so `$...$` inside link URLs or titles is never turned into `<img>`.
        if c == ']' && i + 1 < chars.len() && chars[i + 1] == '(' {
            out.push(']');
            out.push('(');
            i += 2;
            let mut paren_depth = 1usize;
            let mut quote: Option<char> = None;
            while i < chars.len() && paren_depth > 0 {
                let ch = chars[i];
                if ch == '\n' {
                    break;
                }
                out.push(ch);
                if ch == '\\' && i + 1 < chars.len() && chars[i + 1] != '\n' {
                    i += 1;
                    out.push(chars[i]);
                    i += 1;
                    continue;
                }
                if let Some(q) = quote {
                    if ch == q {
                        quote = None;
                    }
                } else {
                    match ch {
                        '"' | '\'' => quote = Some(ch),
                        '(' => paren_depth += 1,
                        ')' => paren_depth -= 1,
                        _ => {}
                    }
                }
                i += 1;
            }
            continue;
        }

        // Skip autolinks like `<http://example.com/$x$>`
        if c == '<' && i + 1 < chars.len() {
            let rest: String = chars[i + 1..].iter().take(12).collect();
            let rest_lower = rest.to_ascii_lowercase();
            if rest_lower.starts_with("http://") || rest_lower.starts_with("https://") {
                while i < chars.len() {
                    let ch = chars[i];
                    out.push(ch);
                    i += 1;
                    if ch == '>' || ch == '\n' {
                        if ch == '\n' {
                            at_line_start = true;
                        }
                        break;
                    }
                }
                continue;
            }
        }

        // Display math: $$ ... $$
        if c == '$' && i + 1 < chars.len() && chars[i + 1] == '$' {
            if let Some(end) = find_char_seq(&chars, i + 2, &['$', '$']) {
                let latex: String = chars[i + 2..end].iter().collect();
                match render_math_for_html(&latex, true) {
                    Some(html) => {
                        let token = trusted_token(prefix, "MATH", trusted.len());
                        trusted.push((token.clone(), html));
                        out.push_str(&token);
                    }
                    None => out.extend(&chars[i..end + 2]),
                }
                i = end + 2;
                continue;
            }
        }

        // Inline math: $ ... $ on one line, non-empty and not whitespace-padded.
        if c == '$' && i + 1 < chars.len() && !chars[i + 1].is_whitespace() {
            let mut j = i + 1;
            let mut end = None;
            while j < chars.len() {
                if chars[j] == '\n' {
                    break;
                }
                if chars[j] == '$' && chars[j - 1] != '\\' {
                    end = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(end) = end {
                let latex: String = chars[i + 1..end].iter().collect();
                if !latex.trim().is_empty() {
                    match render_math_for_html(&latex, false) {
                        Some(html) => {
                            let token = trusted_token(prefix, "MATH", trusted.len());
                            trusted.push((token.clone(), html));
                            out.push_str(&token);
                        }
                        None => out.extend(&chars[i..=end]),
                    }
                    i = end + 1;
                    continue;
                }
            }
        }

        out.push(c);
        if c == '\n' {
            at_line_start = true;
        }
        i += 1;
    }

    out
}

fn find_char_seq(chars: &[char], from: usize, seq: &[char]) -> Option<usize> {
    if seq.is_empty() {
        return Some(from);
    }
    let mut i = from;
    while i + seq.len() <= chars.len() {
        if &chars[i..i + seq.len()] == seq {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn mermaid_export_html(
    src: &str,
    diagram_w: f32,
    flowchart_colors: &FlowchartColors,
    theme_name: &str,
    dark: bool,
) -> String {
    if detect_mermaid_diagram_type(src) == MermaidDiagramType::Flowchart {
        try_flowchart_svg_snippet(src, flowchart_colors, diagram_w)
            .map(|svg| {
                format!(r#"<figure class="mdoxide-mermaid mdoxide-mermaid-svg">{svg}</figure>"#)
            })
            .unwrap_or_else(|| mermaid_fallback_figure(src, theme_name, dark))
    } else {
        mermaid_fallback_figure(src, theme_name, dark)
    }
}

/// Replace trusted-component tokens in rendered HTML with their real markup.
/// Block-level tokens that Comrak wrapped in `<p>...</p>` replace the wrapper.
fn inject_trusted_components(html: &str, replacements: &[(String, String)]) -> String {
    let mut out = html.to_string();
    for (token, fragment) in replacements {
        let block = format!("<p>{token}</p>");
        if out.contains(&block) {
            out = out.replace(&block, fragment);
        } else {
            out = out.replace(token, fragment);
        }
    }
    out
}

fn mermaid_fallback_figure(source: &str, theme_name: &str, dark: bool) -> String {
    let inner = highlighted_code_to_html_spans(source, "mermaid", theme_name, dark);
    format!(
        r#"<figure class="mdoxide-mermaid mdoxide-mermaid-fallback"><figcaption class="mermaid-caption">Mermaid diagram</figcaption><pre class="mermaid-source"><code>{inner}</code></pre></figure>"#
    )
}

fn highlighted_code_to_html_spans(code: &str, lang: &str, theme_name: &str, dark: bool) -> String {
    use crate::markdown::syntax::highlight_code_with_theme;
    let lines = highlight_code_with_theme(code, lang, theme_name, dark);
    let mut s = String::new();
    for line in &lines {
        for seg in &line.segments {
            let color = color32_to_css(seg.foreground);
            let mut style = format!("color:{color}");
            if seg.bold {
                style.push_str(";font-weight:600");
            }
            if seg.italic {
                style.push_str(";font-style:italic");
            }
            if seg.underline {
                style.push_str(";text-decoration:underline");
            }
            s.push_str(&format!(
                r#"<span style="{style}">{}</span>"#,
                html_escape(&seg.text)
            ));
        }
    }
    s
}

fn flowchart_colors_for_export(
    resolution: &HtmlThemeResolution,
    syntax_dark: bool,
) -> FlowchartColors {
    match resolution {
        HtmlThemeResolution::Single(c) => {
            if c.is_dark() {
                FlowchartColors::dark()
            } else {
                FlowchartColors::light()
            }
        }
        HtmlThemeResolution::Auto { .. } => {
            if syntax_dark {
                FlowchartColors::dark()
            } else {
                FlowchartColors::light()
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Images & links
// ─────────────────────────────────────────────────────────────────────────────

fn guess_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
    {
        Some(ref e) if e == "png" => "image/png",
        Some(ref e) if e == "jpg" || e == "jpeg" => "image/jpeg",
        Some(ref e) if e == "gif" => "image/gif",
        Some(ref e) if e == "webp" => "image/webp",
        Some(ref e) if e == "bmp" => "image/bmp",
        Some(ref e) if e == "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn base64_std_encode(data: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let mut buf = [0u8; 3];
        for (i, b) in chunk.iter().enumerate() {
            buf[i] = *b;
        }
        let n = chunk.len();
        let triple = ((buf[0] as u32) << 16) | ((buf[1] as u32) << 8) | (buf[2] as u32);
        out.push(SET[((triple >> 18) & 63) as usize] as char);
        out.push(SET[((triple >> 12) & 63) as usize] as char);
        if n > 1 {
            out.push(SET[((triple >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if n > 2 {
            out.push(SET[(triple & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

use crate::export::options::ImageHandling;

/// Decode `%XX` escapes emitted by Comrak's `escape_href` without turning
/// `+` into a space (file paths are not form-encoded).
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Convert a (possibly percent-encoded) local URL/path into a filesystem
/// path string, dropping query/fragment components first.
fn local_path_from_url(src: &str) -> String {
    let path = src.split('#').next().unwrap_or(src);
    let path = path.split('?').next().unwrap_or(path);
    percent_decode(path)
}

const MAX_EMBED_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_TOTAL_EMBED_BYTES: usize = 50 * 1024 * 1024;

fn is_remote_or_data_or_anchor(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("data:")
        || lower.starts_with('#')
}

fn is_blocked_scheme(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("file:") || lower.starts_with("javascript:") || lower.starts_with("vbscript:")
}

fn minimal_percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("%22"),
            '\'' => out.push_str("%27"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            ' ' => out.push_str("%20"),
            _ => out.push(ch),
        }
    }
    out
}

fn mime_from_image_bytes(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => Some("image/png"),
        Ok(image::ImageFormat::Jpeg) => Some("image/jpeg"),
        Ok(image::ImageFormat::Gif) => Some("image/gif"),
        Ok(image::ImageFormat::WebP) => Some("image/webp"),
        Ok(image::ImageFormat::Bmp) => Some("image/bmp"),
        _ => None,
    }
}

/// Resolve the trust root directory for local image embedding and link resolution.
///
/// Priority:
/// 1. Explicit `options.link_base_path`
/// 2. `workspace_root` (when `source_path` is inside `workspace_root`, or document is unsaved)
/// 3. `source_path.parent()` (`doc_dir`)
fn resolve_image_trust_root(
    options: &HtmlExportOptions,
    source_path: Option<&Path>,
    workspace_root: Option<&Path>,
) -> Option<PathBuf> {
    let custom_base = options.link_base_path.trim();
    if !custom_base.is_empty() {
        return Some(PathBuf::from(custom_base));
    }

    if let Some(ws) = workspace_root {
        if let Some(src) = source_path {
            if let Ok(canon_ws) = ws.canonicalize() {
                let src_in_ws = src
                    .canonicalize()
                    .ok()
                    .or_else(|| src.parent().and_then(|p| p.canonicalize().ok()))
                    .map(|p| p.starts_with(&canon_ws))
                    .unwrap_or(false);
                if src_in_ws {
                    return Some(ws.to_path_buf());
                }
            }
        } else {
            return Some(ws.to_path_buf());
        }
    }

    source_path.and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

fn try_read_trusted_image(
    trust_root: &Path,
    local_rel: &str,
    total_embedded: &mut usize,
) -> Result<(Vec<u8>, &'static str), String> {
    if local_rel.is_empty() {
        return Err("empty image path".to_string());
    }
    let rel_path = Path::new(local_rel);
    if rel_path.is_absolute() || local_rel.starts_with('/') || local_rel.starts_with('\\') {
        return Err(format!("absolute image path rejected: '{}'", local_rel));
    }

    let canon_root = trust_root
        .canonicalize()
        .map_err(|e| format!("cannot canonicalize trust root: {}", e))?;
    let candidate = trust_root.join(rel_path);
    let canon_path = candidate
        .canonicalize()
        .map_err(|e| format!("cannot canonicalize image '{}': {}", local_rel, e))?;

    if !canon_path.starts_with(&canon_root) {
        return Err(format!(
            "image path '{}' escapes trust root '{}'",
            canon_path.display(),
            canon_root.display()
        ));
    }

    let meta = std::fs::metadata(&canon_path)
        .map_err(|e| format!("cannot stat image '{}': {}", canon_path.display(), e))?;
    if !meta.is_file() {
        return Err(format!(
            "image path '{}' is not a regular file",
            canon_path.display()
        ));
    }

    let file = std::fs::File::open(&canon_path)
        .map_err(|e| format!("cannot open image '{}': {}", canon_path.display(), e))?;
    let mut bytes = Vec::new();
    file.take(MAX_EMBED_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read image '{}': {}", canon_path.display(), e))?;

    if bytes.len() as u64 > MAX_EMBED_IMAGE_BYTES {
        return Err(format!(
            "image '{}' exceeds 10 MB single-file limit",
            canon_path.display()
        ));
    }
    if total_embedded.saturating_add(bytes.len()) > MAX_TOTAL_EMBED_BYTES {
        return Err(format!(
            "embedding '{}' would exceed 50 MB total embed limit",
            canon_path.display()
        ));
    }

    let mime = mime_from_image_bytes(&bytes).ok_or_else(|| {
        format!(
            "image '{}' has unsupported or unrecognized bitmap format",
            canon_path.display()
        )
    })?;

    *total_embedded += bytes.len();
    Ok((bytes, mime))
}

fn postprocess_images(
    html: &str,
    trust_root: Option<&Path>,
    embed: bool,
    image_handling: ImageHandling,
) -> Result<String, HtmlExportError> {
    let re = Regex::new(r#"(<img\b[^>]*\bsrc=")([^"]+)(")"#)
        .map_err(|e| HtmlExportError::ConversionError(e.to_string()))?;
    let mut buf = String::with_capacity(html.len() + 256);
    let mut last = 0usize;
    let mut total_embedded: usize = 0;
    let mut skipped_count: usize = 0;

    for cap in re.captures_iter(html) {
        let whole = cap.get(0).unwrap();
        buf.push_str(&html[last..whole.start()]);
        let pfx = cap.get(1).unwrap().as_str();
        let src = cap.get(2).unwrap().as_str();
        let suf = cap.get(3).unwrap().as_str();

        let new_src = if is_blocked_scheme(src) {
            log::warn!("HTML export: blocked unsafe image URL scheme in '{}'", src);
            skipped_count += 1;
            String::new()
        } else if is_remote_or_data_or_anchor(src) {
            minimal_percent_encode(src)
        } else if embed {
            let local = local_path_from_url(src);
            match trust_root {
                Some(root) => match try_read_trusted_image(root, &local, &mut total_embedded) {
                    Ok((bytes, mime)) => {
                        let b64 = base64_std_encode(&bytes);
                        format!("data:{mime};base64,{b64}")
                    }
                    Err(reason) => {
                        log::warn!("HTML export: skipped embedding image '{}': {}", src, reason);
                        skipped_count += 1;
                        minimal_percent_encode(src)
                    }
                },
                None => {
                    log::warn!(
                        "HTML export: skipped embedding local image '{}' (no trust root for unsaved document)",
                        src
                    );
                    skipped_count += 1;
                    minimal_percent_encode(src)
                }
            }
        } else {
            let local = local_path_from_url(src);
            let rel_path = Path::new(&local);
            if rel_path.is_absolute() || local.starts_with('/') || local.starts_with('\\') {
                log::warn!("HTML export: rejected absolute local image path '{}'", src);
                skipped_count += 1;
                minimal_percent_encode(src)
            } else {
                let path = match trust_root {
                    Some(b) => b.join(rel_path),
                    None => PathBuf::from(rel_path),
                };
                let raw = match image_handling {
                    ImageHandling::AbsolutePaths => path
                        .canonicalize()
                        .unwrap_or(path)
                        .to_string_lossy()
                        .replace('\\', "/"),
                    ImageHandling::RelativePaths | ImageHandling::EmbedBase64 => {
                        path.to_string_lossy().replace('\\', "/")
                    }
                };
                html_escape(&minimal_percent_encode(&raw))
            }
        };

        buf.push_str(pfx);
        buf.push_str(&new_src);
        buf.push_str(suf);
        last = whole.end();
    }
    buf.push_str(&html[last..]);

    if skipped_count > 0 {
        log::warn!(
            "HTML export: skipped {} local/unsafe image(s)",
            skipped_count
        );
    }

    Ok(buf)
}

fn postprocess_links(html: &str, base_dir: Option<&Path>) -> Result<String, HtmlExportError> {
    let re = Regex::new(r#"(<a\b[^>]*\bhref=")([^"]+)(")"#)
        .map_err(|e| HtmlExportError::ConversionError(e.to_string()))?;
    let mut buf = String::with_capacity(html.len());
    let mut last = 0usize;
    for cap in re.captures_iter(html) {
        let whole = cap.get(0).unwrap();
        buf.push_str(&html[last..whole.start()]);
        let pfx = cap.get(1).unwrap().as_str();
        let href = cap.get(2).unwrap().as_str();
        let suf = cap.get(3).unwrap().as_str();
        let lower = href.trim().to_ascii_lowercase();

        let new_href = if lower.starts_with("javascript:") || lower.starts_with("vbscript:") {
            log::warn!("HTML export: blocked unsafe link scheme in '{}'", href);
            "#".to_string()
        } else if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:")
            || lower.starts_with("file:")
            || href.starts_with('#')
            || href.contains("://")
        {
            minimal_percent_encode(href)
        } else if let Some(b) = base_dir {
            let split_idx = href.find(['?', '#']).unwrap_or(href.len());
            let (raw_path, suffix) = href.split_at(split_idx);
            let local = local_path_from_url(raw_path);
            let rel = Path::new(&local);
            if rel.is_absolute() || local.starts_with('/') || local.starts_with('\\') {
                minimal_percent_encode(href)
            } else {
                let joined = b.join(rel).to_string_lossy().replace('\\', "/");
                let combined = format!("{joined}{suffix}");
                html_escape(&minimal_percent_encode(&combined))
            }
        } else {
            minimal_percent_encode(href)
        };

        buf.push_str(pfx);
        buf.push_str(&new_href);
        buf.push_str(suf);
        last = whole.end();
    }
    buf.push_str(&html[last..]);
    Ok(buf)
}

fn build_toc_html(markdown: &str) -> String {
    let opts = TocOptions::default();
    let headings = extract_toc_headings(markdown, &opts);
    if headings.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        r#"<nav class="markdown-toc" aria-label="Table of contents"><h2 class="toc-title">Contents</h2><ul>"#,
    );
    for h in headings {
        let esc_anchor = html_escape(&h.anchor);
        let esc_text = html_escape(&h.text);
        s.push_str(&format!(
            "<li class=\"toc-level-{0}\"><a href=\"#{1}\">{2}</a></li>",
            h.level, esc_anchor, esc_text,
        ));
    }
    s.push_str("</ul></nav>");
    s
}

fn extract_frontmatter_comment_raw(md: &str) -> Option<String> {
    let md = md.strip_prefix('\u{feff}').unwrap_or(md);
    if !md.starts_with("---") {
        return None;
    }
    let rest = md.strip_prefix("---")?;
    let end = rest.find("\n---")?;
    Some(rest[..end].to_string())
}

fn build_header_comment(opts: &HtmlExportOptions, source_path: Option<&Path>) -> String {
    if !opts.include_html_comments {
        return String::new();
    }
    use std::time::{SystemTime, UNIX_EPOCH};
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let file_name = source_path
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().replace("--", "- -"))
        .map(|s| html_escape(&s))
        .unwrap_or_default();
    format!(
        "<!-- mdoxide-html-export: theme={:?} self_contained={} file={} ts={ts} -->\n",
        opts.theme, opts.self_contained, file_name
    )
}

fn sanitize_custom_css(css: &str) -> String {
    static STYLE_CLOSE_RE: OnceLock<Regex> = OnceLock::new();
    let re =
        STYLE_CLOSE_RE.get_or_init(|| Regex::new(r"(?i)<\s*/\s*style").expect("style close regex"));
    re.replace_all(css, "\\3c /style").into_owned()
}

fn theme_rules_inner(colors: &ThemeColors) -> String {
    let rules = format!(
        r#"
body {{
    background-color: {bg};
    color: {text};
}}
.markdown-body h1,
.markdown-body h2,
.markdown-body h3,
.markdown-body h4,
.markdown-body h5,
.markdown-body h6 {{
    color: {heading};
}}
.markdown-body h1,
.markdown-body h2 {{
    border-bottom-color: {border};
}}
.markdown-body a {{
    color: {link};
}}
.markdown-body blockquote {{
    color: {blockquote_text};
    border-left-color: {blockquote_border};
}}
.markdown-body code {{
    background-color: {code_bg};
    color: {code_text};
}}
.markdown-body pre {{
    background-color: {code_block_bg};
    border: 1px solid {code_block_border};
}}
.markdown-body th,
.markdown-body td {{
    border-color: {table_border};
}}
.markdown-body th {{
    background-color: {table_header_bg};
}}
.markdown-body hr {{
    background-color: {hr};
}}
.markdown-body table tbody tr:nth-child(even) td {{
    background-color: {table_alt};
}}
.markdown-toc {{
    background-color: {panel};
    border: 1px solid {border_subtle};
}}
.markdown-toc .toc-title {{
    color: {heading};
}}
"#,
        bg = color32_to_css(colors.base.background),
        text = color32_to_css(colors.text.primary),
        heading = color32_to_css(colors.editor.heading),
        border = color32_to_css(colors.base.border),
        border_subtle = color32_to_css(colors.base.border_subtle),
        panel = color32_to_css(colors.base.background_secondary),
        link = color32_to_css(colors.text.link),
        blockquote_text = color32_to_css(colors.editor.blockquote_text),
        blockquote_border = color32_to_css(colors.editor.blockquote_border),
        code_bg = color32_to_css(colors.base.background_tertiary),
        code_text = color32_to_css(colors.text.code),
        code_block_bg = color32_to_css(colors.editor.code_block_bg),
        code_block_border = color32_to_css(colors.editor.code_block_border),
        table_border = color32_to_css(colors.editor.table_border),
        table_header_bg = color32_to_css(colors.editor.table_header_bg),
        hr = color32_to_css(colors.editor.horizontal_rule),
        table_alt = if colors.is_dark() {
            "rgba(255,255,255,0.04)".to_string()
        } else {
            "rgba(0,0,0,0.03)".to_string()
        },
    );
    // Formulas are rasterized once in near-black; invert them on dark themes.
    if colors.is_dark() {
        format!("{rules}\n.mdoxide-math-inline, .mdoxide-math-block img {{ filter: invert(1); }}")
    } else {
        rules
    }
}

fn generate_theme_styles(resolution: &HtmlThemeResolution) -> String {
    match resolution {
        HtmlThemeResolution::Single(colors) => {
            let scheme = if colors.is_dark() { "dark" } else { "light" };
            format!(
                ":root {{ color-scheme: {scheme}; }}\n{}",
                theme_rules_inner(colors)
            )
        }
        HtmlThemeResolution::Auto { light, dark } => {
            format!(
                r#":root {{ color-scheme: light dark; }}
@media (prefers-color-scheme: light) {{
  :root {{ color-scheme: light; }}
  {light_rules}
}}
@media (prefers-color-scheme: dark) {{
  :root {{ color-scheme: dark; }}
  {dark_rules}
}}"#,
                light_rules = theme_rules_inner(light),
                dark_rules = theme_rules_inner(dark),
            )
        }
    }
}

/// Optional MDOxide-facing syntax CSS (spans from ThemeColors) when not using inline-only blocks.
fn syntax_css_from_palette(colors: &ThemeColors) -> String {
    format!(
        r#"
.markdown-body pre code .keyword {{ color: {keyword}; }}
.markdown-body pre code .string {{ color: {string}; }}
.markdown-body pre code .number {{ color: {number}; }}
.markdown-body pre code .comment {{ color: {comment}; font-style: italic; }}
.markdown-body pre code .function {{ color: {function}; }}
.markdown-body pre code .type {{ color: {type_name}; }}
.markdown-body pre code .variable {{ color: {variable}; }}
.markdown-body pre code .operator {{ color: {operator}; }}
.markdown-body pre code .punctuation {{ color: {punctuation}; }}
"#,
        keyword = color32_to_css(colors.syntax.keyword),
        string = color32_to_css(colors.syntax.string),
        number = color32_to_css(colors.syntax.number),
        comment = color32_to_css(colors.syntax.comment),
        function = color32_to_css(colors.syntax.function),
        type_name = color32_to_css(colors.syntax.type_name),
        variable = color32_to_css(colors.syntax.variable),
        operator = color32_to_css(colors.syntax.operator),
        punctuation = color32_to_css(colors.syntax.punctuation),
    )
}

const BASE_CSS: &str = r#"
*, *::before, *::after { box-sizing: border-box; }
body {
    margin: 0;
    padding: 0;
    font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', 'Noto Sans', Helvetica, Arial, sans-serif;
    font-size: 16px;
    line-height: 1.6;
}
.markdown-body {
    max-width: 900px;
    margin: 0 auto;
    padding: 32px 24px;
}
.markdown-body h1, .markdown-body h2, .markdown-body h3,
.markdown-body h4, .markdown-body h5, .markdown-body h6 {
    margin-top: 24px;
    margin-bottom: 16px;
    font-weight: 600;
    line-height: 1.25;
}
.markdown-body h1 { font-size: 2em; border-bottom: 1px solid; padding-bottom: 0.3em; }
.markdown-body h2 { font-size: 1.5em; border-bottom: 1px solid; padding-bottom: 0.3em; }
.markdown-body h3 { font-size: 1.25em; }
.markdown-body h4 { font-size: 1em; }
.markdown-body h5 { font-size: 0.875em; }
.markdown-body h6 { font-size: 0.85em; }
.markdown-body p { margin-top: 0; margin-bottom: 16px; }
.markdown-body a { text-decoration: none; }
.markdown-body a:hover { text-decoration: underline; }
.markdown-body ul, .markdown-body ol {
    margin-top: 0;
    margin-bottom: 16px;
    padding-left: 2em;
}
.markdown-body li { margin-bottom: 4px; }
.markdown-body li + li { margin-top: 4px; }
.markdown-body ul.contains-task-list { list-style-type: none; padding-left: 0; }
.markdown-body .task-list-item { padding-left: 1.5em; position: relative; }
.markdown-body .task-list-item input[type="checkbox"] {
    position: absolute; left: 0; top: 0.3em;
}
.markdown-body blockquote {
    margin: 0 0 16px 0; padding: 0 1em; border-left: 4px solid;
}
.markdown-body blockquote > :first-child { margin-top: 0; }
.markdown-body blockquote > :last-child { margin-bottom: 0; }
.markdown-body code {
    font-family: 'JetBrains Mono', 'Fira Code', 'Consolas', 'Monaco', monospace;
    font-size: 0.9em;
    padding: 0.2em 0.4em;
    border-radius: 4px;
}
.markdown-body pre {
    margin-top: 0; margin-bottom: 16px;
    padding: 16px; overflow: auto; border-radius: 6px; line-height: 1.45;
}
.markdown-body pre code {
    padding: 0; background: transparent; border-radius: 0; font-size: 0.875em;
}
.markdown-body table { border-collapse: collapse; width: 100%; margin-bottom: 16px; }
.markdown-body th, .markdown-body td { padding: 8px 12px; border: 1px solid; }
.markdown-body th { font-weight: 600; text-align: left; }
.markdown-body hr { height: 2px; margin: 24px 0; border: none; }
.markdown-body img { max-width: 100%; height: auto; border-radius: 4px; }
.markdown-body strong { font-weight: 600; }
.markdown-body em { font-style: italic; }
.markdown-body del { text-decoration: line-through; }
.mdoxide-mermaid { margin: 1rem 0; }
.mdoxide-mermaid svg { max-width: 100%; height: auto; display: block; }
.mdoxide-math-block { margin: 1rem 0; text-align: center; }
.mdoxide-math-block img { max-width: 100%; }
.mdoxide-math-inline { display: inline-block; }
.mdoxide-mermaid-fallback .mermaid-caption { font-size: 0.85rem; color: var(--muted, #666); margin-bottom: 0.5rem; }
.markdown-toc { margin-bottom: 2rem; padding: 1rem 1.25rem; border-radius: 8px; }
.markdown-toc .toc-title { margin-top: 0; font-size: 1.1rem; }
.markdown-toc ul { list-style: none; padding-left: 0; margin: 0; }
.markdown-toc li { margin: 0.35rem 0; }
.markdown-toc .toc-level-2 { padding-left: 1rem; }
.markdown-toc .toc-level-3 { padding-left: 2rem; }
.markdown-toc .toc-level-4 { padding-left: 3rem; }
.markdown-toc .toc-level-5 { padding-left: 4rem; }
.markdown-toc .toc-level-6 { padding-left: 5rem; }
"#;

fn generate_paragraph_indent_css(indent: ParagraphIndent) -> String {
    if let Some(em_value) = indent.to_css() {
        format!(
            r#".markdown-body > p {{ text-indent: {em}; }}"#,
            em = em_value
        )
    } else {
        String::new()
    }
}

fn color32_to_css(color: eframe::egui::Color32) -> String {
    format!(
        "rgba({},{},{},{})",
        color.r(),
        color.g(),
        color.b(),
        color.a() as f32 / 255.0
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Full HTML export used by the Save dialog.
#[allow(clippy::too_many_arguments)]
pub fn generate_html_document_export(
    markdown: &str,
    title: Option<&str>,
    resolution: HtmlThemeResolution,
    paragraph_indent: ParagraphIndent,
    syntax_theme_name: &str,
    syntax_dark_mode: bool,
    options: &HtmlExportOptions,
    source_path: Option<&Path>,
) -> Result<String, HtmlExportError> {
    generate_html_document_export_with_workspace(
        markdown,
        title,
        resolution,
        paragraph_indent,
        syntax_theme_name,
        syntax_dark_mode,
        options,
        source_path,
        None,
    )
}

/// Full HTML export with explicit workspace trust root for local image resolution.
#[allow(clippy::too_many_arguments)]
pub fn generate_html_document_export_with_workspace(
    markdown: &str,
    title: Option<&str>,
    resolution: HtmlThemeResolution,
    paragraph_indent: ParagraphIndent,
    syntax_theme_name: &str,
    syntax_dark_mode: bool,
    options: &HtmlExportOptions,
    source_path: Option<&Path>,
    workspace_root: Option<&Path>,
) -> Result<String, HtmlExportError> {
    let header_comment = build_header_comment(options, source_path);

    let fm_note = if options.include_html_comments {
        extract_frontmatter_comment_raw(markdown)
            .map(|fm| {
                let sanitized = fm.replace("--", "- -");
                format!(
                    "<!-- mdoxide:frontmatter\n{}\n-->\n\n",
                    html_escape(&sanitized)
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    let prefix = trusted_token_prefix(markdown);
    let (md2, mermaids) = extract_mermaid_fences(markdown, &prefix);
    let mut trusted: Vec<(String, String)> = Vec::new();
    let md2 = replace_math_with_images(&md2, &prefix, &mut trusted);

    let mut comrak_opts = Options::default();
    comrak_opts.extension.strikethrough = true;
    comrak_opts.extension.table = true;
    comrak_opts.extension.autolink = true;
    comrak_opts.extension.tasklist = true;
    comrak_opts.extension.footnotes = true;
    comrak_opts.extension.header_ids = Some(String::new());
    comrak_opts.extension.front_matter_delimiter = Some("---".to_string());
    comrak_opts.render.unsafe_ = options.allow_active_content;
    comrak_opts.render.sourcepos = options.include_html_comments;

    let adapter = MDOxideHtmlHighlighter {
        theme_name: syntax_theme_name,
        dark_mode: syntax_dark_mode,
    };
    let mut plugins = Plugins::default();
    if options.include_syntax_highlighting {
        plugins.render.codefence_syntax_highlighter = Some(&adapter);
    }

    let mut body = markdown_to_html_with_plugins(&md2, &comrak_opts, &plugins);

    let fc = flowchart_colors_for_export(&resolution, syntax_dark_mode);
    for (i, src) in mermaids.iter().enumerate() {
        let token = trusted_token(&prefix, "MERMAID", i);
        trusted.push((
            token,
            mermaid_export_html(src, 820.0, &fc, syntax_theme_name, syntax_dark_mode),
        ));
    }
    body = inject_trusted_components(&body, &trusted);

    let base = resolve_image_trust_root(options, source_path, workspace_root);
    let base_ref = base.as_deref();

    let img_handling = if options.self_contained {
        ImageHandling::EmbedBase64
    } else {
        options.image_handling
    };
    body = postprocess_images(&body, base_ref, options.self_contained, img_handling)?;
    if !options.self_contained {
        body = postprocess_links(&body, base_ref)?;
    }

    let toc = if options.include_outline {
        build_toc_html(markdown)
    } else {
        String::new()
    };

    let theme_css = generate_theme_styles(&resolution);
    let extra_syntax = if options.include_syntax_highlighting {
        String::new()
    } else {
        match &resolution {
            HtmlThemeResolution::Single(c) => syntax_css_from_palette(c),
            HtmlThemeResolution::Auto { light, .. } => syntax_css_from_palette(light),
        }
    };

    let indent_css = generate_paragraph_indent_css(paragraph_indent);
    let custom = options
        .custom_css
        .as_deref()
        .map(sanitize_custom_css)
        .unwrap_or_default();

    let doc_title = title.unwrap_or("Exported Document");
    let use_theme = options.use_theme_colors;
    let style_block = if use_theme {
        format!("{BASE_CSS}\n{theme_css}\n{extra_syntax}\n{indent_css}\n{custom}")
    } else {
        format!("{BASE_CSS}\n{indent_css}\n{custom}")
    };

    let title_block = if options.include_title {
        format!(
            r#"<header class="doc-title"><h1>{}</h1></header>"#,
            html_escape(doc_title)
        )
    } else {
        String::new()
    };

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <meta name="generator" content="MDOxide">
    <title>{title}</title>
    <style>
{styles}
    </style>
</head>
<body>
{comments}{fm}{article_open}
    {title_el}{toc}
{body}
{article_close}
</body>
</html>"#,
        title = html_escape(doc_title),
        styles = style_block,
        comments = header_comment,
        fm = fm_note,
        article_open = r#"<article class="markdown-body">"#,
        title_el = title_block,
        toc = toc,
        body = body,
        article_close = r#"</article>"#,
    );

    Ok(html)
}

/// Backwards-compatible helper: single resolved palette, syntax on, title on, self-contained by palette.
pub fn generate_html_document(
    markdown: &str,
    title: Option<&str>,
    theme_colors: &ThemeColors,
    include_syntax_css: bool,
    paragraph_indent: ParagraphIndent,
) -> Result<String, HtmlExportError> {
    let syn_dark = theme_colors.is_dark();
    let syn_name = if syn_dark {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    };
    let opts = HtmlExportOptions {
        include_syntax_highlighting: include_syntax_css,
        use_theme_colors: true,
        include_title: true,
        self_contained: true,
        ..Default::default()
    };
    generate_html_document_export(
        markdown,
        title,
        HtmlThemeResolution::Single(theme_colors.clone()),
        paragraph_indent,
        syn_name,
        syn_dark,
        &opts,
        None,
    )
}

pub fn generate_html_fragment(markdown: &str) -> Result<String, HtmlExportError> {
    let mut comrak_opts = Options::default();
    comrak_opts.extension.strikethrough = true;
    comrak_opts.extension.table = true;
    comrak_opts.extension.autolink = true;
    comrak_opts.extension.tasklist = true;
    comrak_opts.extension.footnotes = true;
    comrak_opts.extension.header_ids = Some(String::new());
    comrak_opts.render.unsafe_ = false;
    let prefix = trusted_token_prefix(markdown);
    let mut trusted = Vec::new();
    let markdown = replace_math_with_images(markdown, &prefix, &mut trusted);
    let html = comrak::markdown_to_html(&markdown, &comrak_opts);
    Ok(inject_trusted_components(&html, &trusted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_markdown_body() {
        let md = "# Hello\n\nWorld";
        let mut o = Options::default();
        o.extension.header_ids = Some(String::new());
        o.render.unsafe_ = true;
        let h = comrak::markdown_to_html(md, &o);
        assert!(h.contains("<h1"));
    }

    #[test]
    fn test_generate_html_document_smoke() {
        let md = "# Test\n\n```rust\nlet x=1;\n```\n";
        let c = ThemeColors::light();
        let html = generate_html_document(md, Some("T"), &c, true, ParagraphIndent::Off).unwrap();
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(
            html.contains("<pre") && html.contains("<code"),
            "expected fenced code in HTML (len {})\n{}",
            html.len(),
            html
        );
    }

    #[test]
    fn test_color32_to_css() {
        let c = eframe::egui::Color32::from_rgb(1, 2, 3);
        assert!(color32_to_css(c).contains("1"));
    }

    #[test]
    fn math_spans_become_inline_images() {
        let md = "inline $x^2$ and\n\n$$\n\\frac{a}{b}\n$$\n";
        let prefix = trusted_token_prefix(md);
        let mut trusted = Vec::new();
        let placeholder = replace_math_with_images(md, &prefix, &mut trusted);
        assert!(!placeholder.contains("$x^2$"));
        assert_eq!(trusted.len(), 2);
        assert!(trusted
            .iter()
            .any(|(_, h)| h.contains("mdoxide-math-inline")));
        assert!(trusted
            .iter()
            .any(|(_, h)| h.contains("mdoxide-math-block")));
        assert!(trusted
            .iter()
            .all(|(_, h)| h.contains("data:image/png;base64,")));
    }

    #[test]
    fn math_inside_code_is_untouched() {
        let md = "```\n$x$\n```\n\n`$y$`\n";
        let prefix = trusted_token_prefix(md);
        let mut trusted = Vec::new();
        assert_eq!(replace_math_with_images(md, &prefix, &mut trusted), md);
        assert!(trusted.is_empty());
    }

    #[test]
    fn default_export_keeps_math_and_mermaid_but_filters_raw_html() {
        let md = "Inline $x^2$\n\n$$\n\\frac{a}{b}\n$$\n\n```mermaid\nflowchart TD\n    A --> B\n```\n\n<script>alert(1)</script>\n\n<div onclick=\"x\">hi</div>\n";
        let c = ThemeColors::light();
        let opts = HtmlExportOptions::default();
        let html = generate_html_document_export(
            md,
            Some("T"),
            HtmlThemeResolution::Single(c),
            ParagraphIndent::Off,
            "InspiredGitHub",
            false,
            &opts,
            None,
        )
        .unwrap();
        assert!(
            html.contains("mdoxide-math-inline"),
            "inline math missing:\n{html}"
        );
        assert!(
            html.contains("mdoxide-math-block"),
            "block math missing:\n{html}"
        );
        assert!(html.contains("mdoxide-mermaid"), "mermaid missing:\n{html}");
        assert!(!html.contains("<script>"), "raw script leaked");
        assert!(!html.contains("onclick="), "raw html leaked");
    }

    #[test]
    fn self_contained_export_embeds_percent_encoded_image_paths() {
        let dir = std::env::temp_dir().join(format!(
            "mdoxide-html-export-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // Minimal valid 1x1 transparent PNG so bitmap magic-number validation passes.
        let valid_1x1_png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let names = ["中文图片.png", "space name.png", "ascii.png"];
        for name in names {
            std::fs::write(dir.join(name), valid_1x1_png).unwrap();
        }
        let md = "![a](中文图片.png)\n\n![b](<space name.png>)\n\n![c](ascii.png)\n";
        let source = dir.join("doc.md");
        let c = ThemeColors::light();
        let opts = HtmlExportOptions::default();
        let html = generate_html_document_export(
            md,
            Some("T"),
            HtmlThemeResolution::Single(c),
            ParagraphIndent::Off,
            "InspiredGitHub",
            false,
            &opts,
            Some(&source),
        )
        .unwrap();
        assert_eq!(
            html.matches("src=\"data:image/png;base64,").count(),
            3,
            "expected all three local images embedded:\n{html}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn percent_decode_local_urls() {
        assert_eq!(percent_decode("%E4%B8%AD%E6%96%87.png"), "中文.png");
        assert_eq!(percent_decode("a%20b+c.png"), "a b+c.png");
        assert_eq!(local_path_from_url("img%20name.png#frag"), "img name.png");
    }

    #[test]
    fn walkthrough_render_mermaid_sample() {
        let markdown = "# Mermaid\n\n```mermaid\nflowchart TD\n    A[开始] --> B{判断}\n    B -->|是| C[执行]\n    B -->|否| D[结束]\n```\n";
        let dir = tempfile::tempdir().unwrap();
        let html = generate_html_document(
            markdown,
            Some("Mermaid"),
            &ThemeColors::light(),
            true,
            ParagraphIndent::Off,
        )
        .expect("mermaid HTML generation must succeed");
        let path = dir.path().join("walkthrough-mermaid.html");
        std::fs::write(&path, &html).unwrap();
        assert!(path.exists());
        assert!(html.contains("<svg"), "flowchart should be embedded as SVG");
    }

    #[test]
    fn walkthrough_render_sample() {
        let dir = tempfile::tempdir().unwrap();
        let html = generate_html_document(
            crate::export::WALKTHROUGH_MARKDOWN,
            Some("导出走查"),
            &ThemeColors::light(),
            true,
            ParagraphIndent::Off,
        )
        .expect("walkthrough HTML generation must succeed");
        let path = dir.path().join("walkthrough.html");
        std::fs::write(&path, &html).unwrap();
        assert!(path.exists());
        assert!(!html.is_empty());
    }

    #[test]
    fn blocks_absolute_and_traversal_images_and_unsaved_local_images() {
        let dir =
            std::env::temp_dir().join(format!("mdoxide-html-sec-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let secret = dir.join("secret.png");
        let valid_1x1_png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        std::fs::write(&secret, valid_1x1_png).unwrap();
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let doc = sub.join("doc.md");

        let md = "![abs](/etc/passwd)\n\n![trav](../secret.png)\n";
        let opts = HtmlExportOptions::default();
        let html = generate_html_document_export(
            md,
            Some("T"),
            HtmlThemeResolution::Single(ThemeColors::light()),
            ParagraphIndent::Off,
            "InspiredGitHub",
            false,
            &opts,
            Some(&doc),
        )
        .unwrap();
        assert!(!html.contains("data:image/png;base64,"));

        // Unsaved document without workspace_root must never read local disk images
        let unsaved_html = generate_html_document_export(
            "![local](secret.png)",
            Some("T"),
            HtmlThemeResolution::Single(ThemeColors::light()),
            ParagraphIndent::Off,
            "InspiredGitHub",
            false,
            &opts,
            None,
        )
        .unwrap();
        assert!(!unsaved_html.contains("data:image/png;base64,"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn math_not_replaced_inside_link_url_or_title() {
        let md = "[a](http://x/$x$ \"title $y$\")\n\nInline $z$\n";
        let prefix = trusted_token_prefix(md);
        let mut trusted = Vec::new();
        let out = replace_math_with_images(md, &prefix, &mut trusted);
        assert!(out.contains("[a](http://x/$x$ \"title $y$\")"));
        assert_eq!(trusted.len(), 1);
    }

    #[test]
    fn sanitizes_custom_css_style_escape_and_attribute_quotes() {
        let opts = HtmlExportOptions {
            custom_css: Some("body { color: red; }</StYlE><script>alert(1)</script>".to_string()),
            self_contained: false,
            ..Default::default()
        };
        let md = "![x](foo%22%20onclick=alert(1))\n\n[lnk](sub/doc.md?a=1#sec)";
        let html = generate_html_document_export(
            md,
            Some("T"),
            HtmlThemeResolution::Single(ThemeColors::light()),
            ParagraphIndent::Off,
            "InspiredGitHub",
            false,
            &opts,
            Some(Path::new("/tmp/doc.md")),
        )
        .unwrap();
        assert!(!html.to_ascii_lowercase().contains("</style><script>"));
        assert!(!html.contains(r#"src="/tmp/foo" onclick="#));
        assert!(html.contains("sub/doc.md?a=1#sec"));
    }

    #[test]
    fn header_comment_hides_full_path_and_escapes_comment_close() {
        let mut opts = HtmlExportOptions {
            include_html_comments: true,
            ..Default::default()
        };
        let comment = build_header_comment(&opts, Some(Path::new("/home/user/secret--name-->.md")));
        assert!(!comment.contains("/home/user/"));
        assert!(comment.contains("secret- -name- -&gt;.md"));
        assert!(!comment.contains("--&gt; -->") || !comment.contains("name-->"));

        opts.include_html_comments = false;
        assert!(build_header_comment(&opts, Some(Path::new("/home/user/a.md"))).is_empty());
    }

    #[test]
    fn self_contained_export_excludes_local_svg_images() {
        let dir = tempfile::tempdir().unwrap();
        let valid_1x1_png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        std::fs::write(
            dir.path().join("icon.svg"),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
        )
        .unwrap();
        std::fs::write(dir.path().join("ok.png"), valid_1x1_png).unwrap();

        let doc = dir.path().join("doc.md");
        let opts = HtmlExportOptions::default();
        let html = generate_html_document_export(
            "![s](icon.svg)\n\n![p](ok.png)\n",
            Some("T"),
            HtmlThemeResolution::Single(ThemeColors::light()),
            ParagraphIndent::Off,
            "InspiredGitHub",
            false,
            &opts,
            Some(&doc),
        )
        .unwrap();

        assert_eq!(html.matches("data:image/png;base64,").count(), 1);
        assert!(!html.contains("data:image/svg+xml"));
        assert!(!html.contains("<script>alert(1)</script>"));
    }

    #[test]
    fn math_in_link_url_does_not_inject_dom_on_export() {
        let md = "[click](https://example.com/$x^2$)\n\nInline $y^2$\n";
        let opts = HtmlExportOptions::default();
        let html = generate_html_document_export(
            md,
            Some("T"),
            HtmlThemeResolution::Single(ThemeColors::light()),
            ParagraphIndent::Off,
            "InspiredGitHub",
            false,
            &opts,
            None,
        )
        .unwrap();

        assert!(
            html.contains(r#"href="https://example.com/$x%5E2$""#)
                || html.contains(r#"href="https://example.com/$x^2$""#)
        );
        assert_eq!(html.matches(r#"class="mdoxide-math-inline""#).count(), 1);
    }
}
