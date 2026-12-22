//! Syntax highlighting configuration and per-line highlighting for `MDOxideEditor`.

use super::editor::MDOxideEditor;
use super::line_cache::HighlightedSegment;
use crate::markdown::syntax::{highlight_code, highlight_code_with_theme};

#[allow(dead_code)]
impl MDOxideEditor {
    /// Returns whether syntax highlighting is enabled.
    #[must_use]
    pub fn is_syntax_enabled(&self) -> bool {
        self.syntax_enabled
    }

    /// Sets whether syntax highlighting is enabled.
    ///
    /// When enabled and a language is set, the editor will apply syntax-aware
    /// coloring to the text. This only affects visible lines for performance.
    ///
    /// # Note
    /// Changing this invalidates the line cache.
    pub fn set_syntax_enabled(&mut self, enabled: bool) {
        if self.syntax_enabled != enabled {
            self.syntax_enabled = enabled;
            self.line_cache.invalidate();
        }
    }

    /// Returns the current syntax language.
    #[must_use]
    pub fn syntax_language(&self) -> Option<&str> {
        self.syntax_language.as_deref()
    }

    /// Sets the syntax highlighting language.
    ///
    /// # Arguments
    /// * `language` - Language identifier (e.g., "rust", "python", "js")
    ///
    /// # Note
    /// Changing the language invalidates the line cache.
    pub fn set_syntax_language(&mut self, language: Option<String>) {
        if self.syntax_language != language {
            self.syntax_language = language;
            if self.syntax_enabled {
                self.line_cache.invalidate();
            }
        }
    }

    /// Returns whether dark mode syntax theme is active.
    #[must_use]
    pub fn is_syntax_dark_mode(&self) -> bool {
        self.syntax_dark_mode
    }

    /// Sets whether to use dark mode syntax theme.
    ///
    /// # Note
    /// Changing the theme invalidates the line cache.
    /// Only affects theme selection when no specific theme name is set.
    pub fn set_syntax_dark_mode(&mut self, dark_mode: bool) {
        if self.syntax_dark_mode != dark_mode {
            self.syntax_dark_mode = dark_mode;
            // Update theme hash when dark mode changes
            // (only affects theme selection when no specific theme name is set)
            self.syntax_theme_hash = Self::compute_theme_hash(&self.syntax_theme_name, dark_mode);
            if self.syntax_enabled {
                self.line_cache.invalidate();
            }
        }
    }

    /// Returns the current syntax theme hash (for cache key).
    #[must_use]
    pub fn syntax_theme_hash(&self) -> u64 {
        self.syntax_theme_hash
    }

    /// Sets the syntax theme hash directly.
    ///
    /// This is used when the syntax theme is specified by name
    /// (e.g., "Dracula", "Nord") rather than just dark/light mode.
    ///
    /// # Note
    /// Changing the theme hash invalidates the line cache.
    pub fn set_syntax_theme_hash(&mut self, hash: u64) {
        if self.syntax_theme_hash != hash {
            self.syntax_theme_hash = hash;
            if self.syntax_enabled {
                self.line_cache.invalidate();
            }
        }
    }

    /// Configures syntax highlighting settings at once.
    ///
    /// This is a convenience method for setting all syntax options together.
    ///
    /// # Arguments
    /// * `enabled` - Whether syntax highlighting is enabled
    /// * `language` - Language identifier (e.g., "rust", "python")
    /// * `dark_mode` - Whether to use dark mode syntax theme
    /// * `theme_name` - Optional theme name (e.g., "Dracula", "Nord"). If None, uses dark/light default.
    pub fn configure_syntax(
        &mut self,
        enabled: bool,
        language: Option<String>,
        dark_mode: bool,
        theme_name: Option<String>,
    ) {
        // Compute the new theme hash based on theme name or dark/light mode
        let new_theme_hash = Self::compute_theme_hash(&theme_name, dark_mode);

        let needs_invalidation = enabled != self.syntax_enabled
            || language != self.syntax_language
            || dark_mode != self.syntax_dark_mode
            || theme_name != self.syntax_theme_name
            || new_theme_hash != self.syntax_theme_hash;

        self.syntax_enabled = enabled;
        self.syntax_language = language;
        self.syntax_dark_mode = dark_mode;
        self.syntax_theme_name = theme_name;
        self.syntax_theme_hash = new_theme_hash;

        if needs_invalidation {
            self.line_cache.invalidate();
        }
    }

    /// Computes a hash for the syntax theme based on theme name or dark/light mode.
    pub(super) fn compute_theme_hash(theme_name: &Option<String>, dark_mode: bool) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        match theme_name {
            Some(name) if !name.is_empty() => {
                // Hash the theme name for specific themes
                name.hash(&mut hasher);
            }
            _ => {
                // Use dark/light mode marker for auto-selection
                if dark_mode { 1u8 } else { 2u8 }.hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// Highlights a single line of text for rendering.
    ///
    /// This method uses the syntax highlighter to colorize a single line,
    /// converting the output to the `HighlightedSegment` format used by the cache.
    ///
    /// # Arguments
    /// * `line_content` - The text content to highlight (without trailing newline)
    /// * `language` - Language identifier for syntax highlighting
    ///
    /// # Returns
    /// A vector of `HighlightedSegment` for the line.
    pub(super) fn highlight_line(
        &self,
        line_content: &str,
        language: &str,
    ) -> Vec<HighlightedSegment> {
        // Add newline for proper syntax parsing (syntect expects it)
        let content_with_newline = format!("{}\n", line_content);

        // Use the syntax highlighter with the configured theme
        let highlighted_lines = match &self.syntax_theme_name {
            Some(theme_name) if !theme_name.is_empty() => {
                // Use the specific theme name
                highlight_code_with_theme(
                    &content_with_newline,
                    language,
                    theme_name,
                    self.syntax_dark_mode,
                )
            }
            _ => {
                // Fall back to dark/light mode auto-selection
                highlight_code(&content_with_newline, language, self.syntax_dark_mode)
            }
        };

        // Convert to HighlightedSegment format
        // The highlighter returns one HighlightedLine per input line
        if let Some(first_line) = highlighted_lines.first() {
            first_line
                .segments
                .iter()
                .map(|seg| {
                    // Strip trailing newline from the last segment if present
                    let text = seg.text.trim_end_matches(['\r', '\n']).to_string();
                    HighlightedSegment {
                        text,
                        color: seg.foreground,
                    }
                })
                .filter(|seg| !seg.text.is_empty() || highlighted_lines.len() == 1)
                .collect()
        } else {
            // Empty line - return empty segments
            vec![]
        }
    }
}
