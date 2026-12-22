//! Export Options and Configuration
//!
//! This module defines image handling options for HTML document export.

use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Image Handling
// ─────────────────────────────────────────────────────────────────────────────

/// How to handle images in exported HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ImageHandling {
    /// Embed images as base64 data URIs (standalone, larger files)
    #[default]
    EmbedBase64,
    /// Keep relative paths (requires images to be available)
    RelativePaths,
    /// Convert to absolute paths
    AbsolutePaths,
}

impl ImageHandling {
    /// Localized display label for UI.
    pub fn label_localized(&self) -> String {
        match self {
            ImageHandling::EmbedBase64 => rust_i18n::t!("dialog.html_export.image_embed_base64"),
            ImageHandling::RelativePaths => {
                rust_i18n::t!("dialog.html_export.image_relative_paths")
            }
            ImageHandling::AbsolutePaths => {
                rust_i18n::t!("dialog.html_export.image_absolute_paths")
            }
        }
        .to_string()
    }

    /// Get all available image handling options.
    pub fn all() -> &'static [ImageHandling] {
        &[
            ImageHandling::EmbedBase64,
            ImageHandling::RelativePaths,
            ImageHandling::AbsolutePaths,
        ]
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_image_handling_default() {
        assert_eq!(ImageHandling::default(), ImageHandling::EmbedBase64);
    }
}
