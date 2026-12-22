//! Icon loading utilities for MDOxide
//!
//! This module provides helper functions to load PNG icons and convert them
//! to `egui::IconData` for use as window icons, and to load PNG images as
//! textures for display in the UI.

use eframe::egui::{self, FontFamily, FontId, RichText};
use image::GenericImageView;
use std::sync::{Arc, OnceLock};

/// Named egui font family for Phosphor toolbar icons.
pub const PHOSPHOR_FONT_FAMILY: &str = "phosphor";

static PHOSPHOR_FONT_FAMILY_ARC: OnceLock<Arc<str>> = OnceLock::new();

/// Build a [`FontId`] for rendering a Phosphor icon glyph.
pub fn phosphor_font(size: f32) -> FontId {
    let family = PHOSPHOR_FONT_FAMILY_ARC
        .get_or_init(|| Arc::from(PHOSPHOR_FONT_FAMILY))
        .clone();
    FontId::new(size, FontFamily::Name(family))
}

/// Truncate `text` to fit within `max_width` pixels, accounting for wide (CJK) characters.
pub fn truncate_text_cjk(text: &str, max_width: f32, font_size: f32) -> String {
    use unicode_width::UnicodeWidthChar;

    let unit_width = (font_size * 0.55).max(1.0);
    let max_units = (max_width / unit_width).floor().max(0.0) as usize;
    if max_units < 4 {
        return text.to_string();
    }

    let total_units: usize = text.chars().map(|c| c.width().unwrap_or(1).max(1)).sum();
    if total_units <= max_units {
        return text.to_string();
    }

    let budget = max_units.saturating_sub(2);
    let mut used = 0usize;
    let mut end_byte = 0usize;
    for (idx, ch) in text.char_indices() {
        let w = ch.width().unwrap_or(1).max(1);
        if used + w > budget {
            break;
        }
        used += w;
        end_byte = idx + ch.len_utf8();
    }
    format!("{}…", &text[..end_byte])
}

/// Build [`RichText`] for a Phosphor icon at the given size.
pub fn phosphor_rich_text(icon: &str, size: f32) -> RichText {
    RichText::new(icon).font(phosphor_font(size))
}

/// Default icon PNG embedded at compile time (256x256 for good quality)
/// Falls back gracefully if the icon file doesn't exist during development.
#[cfg(feature = "bundle-icon")]
const EMBEDDED_ICON: &[u8] = include_bytes!("../../assets/icons/icon_256.png");

/// Load icon data from PNG bytes.
///
/// Converts PNG image data into `egui::IconData` suitable for window icons.
/// The PNG should be a square image (recommended sizes: 64, 128, 256 pixels).
///
/// # Arguments
///
/// * `png_data` - Raw PNG file bytes
///
/// # Returns
///
/// `Some(IconData)` on success, `None` if the PNG couldn't be decoded.
///
/// # Example
///
/// ```rust,ignore
/// let icon_bytes = include_bytes!("../assets/icons/icon_256.png");
/// if let Some(icon) = load_icon_from_png(icon_bytes) {
///     native_options.viewport = native_options.viewport.with_icon(icon);
/// }
/// ```
pub fn load_icon_from_png(png_data: &[u8]) -> Option<egui::IconData> {
    let image = image::load_from_memory(png_data).ok()?;
    let rgba = image.to_rgba8();
    let (width, height) = image.dimensions();

    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

/// Load icon from a file path.
///
/// Attempts to load a PNG icon from the filesystem. Useful for development
/// when icons aren't embedded yet.
///
/// # Arguments
///
/// * `path` - Path to the PNG file
///
/// # Returns
///
/// `Some(IconData)` on success, `None` if the file couldn't be read or decoded.
#[allow(dead_code)]
pub fn load_icon_from_file(path: &std::path::Path) -> Option<egui::IconData> {
    let data = std::fs::read(path).ok()?;
    load_icon_from_png(&data)
}

/// Get the application icon for use in native window options.
///
/// This function attempts to load the application icon in the following order:
/// 1. Embedded icon (if `bundle-icon` feature is enabled)
/// 2. Icon from assets directory (development fallback)
/// 3. None (graceful degradation)
///
/// # Returns
///
/// An `Arc<egui::IconData>` if an icon could be loaded, otherwise `None`.
pub fn get_app_icon() -> Option<Arc<egui::IconData>> {
    // Try embedded icon first (release builds with bundle-icon feature)
    #[cfg(feature = "bundle-icon")]
    if let Some(icon) = load_icon_from_png(EMBEDDED_ICON) {
        log::info!("Loaded embedded application icon");
        return Some(Arc::new(icon));
    }

    // Development fallback: try loading from assets directory
    let icon_paths = [
        "assets/icons/icon_256.png",
        "assets/icons/icon_128.png",
        "assets/icons/icon_64.png",
    ];

    for path in &icon_paths {
        let path = std::path::Path::new(path);
        if path.exists() {
            if let Some(icon) = load_icon_from_file(path) {
                log::info!("Loaded application icon from: {}", path.display());
                return Some(Arc::new(icon));
            }
        }
    }

    log::debug!("No application icon found, using default");
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_icon_from_png_invalid_data() {
        let invalid_data = b"not a png file";
        assert!(load_icon_from_png(invalid_data).is_none());
    }

    #[test]
    fn test_load_icon_from_file_nonexistent() {
        let path = std::path::Path::new("nonexistent_icon.png");
        assert!(load_icon_from_file(path).is_none());
    }
}
