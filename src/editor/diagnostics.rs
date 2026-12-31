//! Editor diagnostic types shared by Mermaid validation and the editor's
//! wavy-underline rendering.
//!
//! These types were originally defined in the removed LSP client module; the
//! editor and Mermaid parser still rely on them for inline diagnostics.

/// Diagnostic severity (mirrors the LSP spec values 1–4).
///
/// All variants are kept so callers can match the full severity range even
/// though only `Warning` is currently produced (Mermaid validation).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagnosticSeverity {
    Error = 1,
    Warning = 2,
    Information = 3,
    Hint = 4,
}

/// A single diagnostic entry pointing at a source range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticEntry {
    /// 0-indexed start line.
    pub start_line: usize,
    /// 0-indexed start column (character column for rendering).
    pub start_col: usize,
    /// 0-indexed end line.
    pub end_line: usize,
    /// 0-indexed end column.
    pub end_col: usize,
    /// Severity.
    pub severity: DiagnosticSeverity,
    /// Human-readable message.
    pub message: String,
    /// Optional source string (e.g. "mermaid").
    pub source: Option<String>,
}
