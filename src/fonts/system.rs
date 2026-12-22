//! System font enumeration, locale detection, and safe font loading via `font_kit`.

use egui::FontData;
use font_kit::family_name::FamilyName;
use font_kit::handle::Handle;
use font_kit::properties::Properties;
use font_kit::source::SystemSource;
use log::{info, warn};
use std::sync::{Arc, OnceLock};

use super::cache::{
    get_cached_memory_font, get_cached_system_font, insert_cached_memory_font,
    insert_cached_system_font,
};
use crate::config::CjkFontPreference;

/// Cache for system font list (expensive to compute, do once).
static SYSTEM_FONTS_CACHE: OnceLock<Vec<String>> = OnceLock::new();

// ─────────────────────────────────────────────────────────────────────────────
// System Locale Detection for CJK Font Preloading
// ─────────────────────────────────────────────────────────────────────────────

/// Detect the system locale and return the appropriate CJK font to preload.
///
/// This checks the Windows system locale and returns the CJK preference that
/// matches the user's system language. This enables preloading only the ONE
/// CJK font the user likely needs (~20MB) instead of all four (~80MB).
///
/// Returns `None` for non-CJK locales (font loading remains fully lazy).
#[cfg(target_os = "windows")]
pub fn detect_system_cjk_locale() -> Option<CjkFontPreference> {
    // Try Windows API first via GetUserDefaultLocaleName
    // Locale names follow BCP-47 format: "ja-JP", "ko-KR", "zh-CN", "zh-TW", etc.

    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLocaleName(locale_name: *mut u16, locale_name_len: i32) -> i32;
    }

    let mut buffer = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    let len = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };

    if len > 0 {
        let locale = String::from_utf16_lossy(&buffer[..(len as usize - 1)]);
        let locale_lower = locale.to_lowercase();

        info!("Detected system locale: {}", locale);

        // Check for CJK locales
        if locale_lower.starts_with("ja") {
            info!("System locale is Japanese - will preload Japanese font");
            return Some(CjkFontPreference::Japanese);
        } else if locale_lower.starts_with("ko") {
            info!("System locale is Korean - will preload Korean font");
            return Some(CjkFontPreference::Korean);
        } else if locale_lower.starts_with("zh-cn")
            || locale_lower.starts_with("zh-hans")
            || locale_lower.starts_with("zh-sg")
        {
            info!("System locale is Simplified Chinese - will preload SC font");
            return Some(CjkFontPreference::SimplifiedChinese);
        } else if locale_lower.starts_with("zh-tw")
            || locale_lower.starts_with("zh-hant")
            || locale_lower.starts_with("zh-hk")
            || locale_lower.starts_with("zh-mo")
        {
            info!("System locale is Traditional Chinese - will preload TC font");
            return Some(CjkFontPreference::TraditionalChinese);
        }
    }

    info!("System locale is not CJK - fonts will load on-demand");
    None
}

#[cfg(target_os = "macos")]
pub fn detect_system_cjk_locale() -> Option<CjkFontPreference> {
    // On macOS, check LANG environment variable or use defaults read
    if let Ok(lang) = std::env::var("LANG") {
        let lang_lower = lang.to_lowercase();
        if lang_lower.starts_with("ja") {
            return Some(CjkFontPreference::Japanese);
        } else if lang_lower.starts_with("ko") {
            return Some(CjkFontPreference::Korean);
        } else if lang_lower.contains("zh_cn") || lang_lower.contains("zh-hans") {
            return Some(CjkFontPreference::SimplifiedChinese);
        } else if lang_lower.contains("zh_tw") || lang_lower.contains("zh-hant") {
            return Some(CjkFontPreference::TraditionalChinese);
        }
    }
    None
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn detect_system_cjk_locale() -> Option<CjkFontPreference> {
    // On Linux, check LANG or LC_ALL environment variables
    let lang = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default()
        .to_lowercase();

    if lang.starts_with("ja") {
        Some(CjkFontPreference::Japanese)
    } else if lang.starts_with("ko") {
        Some(CjkFontPreference::Korean)
    } else if lang.contains("zh_cn") || lang.contains("zh.") {
        Some(CjkFontPreference::SimplifiedChinese)
    } else if lang.contains("zh_tw") || lang.contains("zh_hk") {
        Some(CjkFontPreference::TraditionalChinese)
    } else {
        None
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// System Font Detection & Loading
// ─────────────────────────────────────────────────────────────────────────────

/// Attempt to load a specific system font from a list of candidates.
///
/// Returns `Some(Arc<FontData>)` for the first candidate found on the system.
pub(super) fn load_system_font(families: &[&str]) -> Option<Arc<FontData>> {
    load_system_font_with_preference(None, families)
}

/// Load a system font, trying user preference first (if set), then falling back to candidates.
pub(super) fn load_system_font_with_preference(
    preference: Option<&str>,
    candidates: &[&str],
) -> Option<Arc<FontData>> {
    if let Some(pref) = preference {
        if !pref.is_empty() {
            match load_system_font_by_name(pref) {
                Ok(data) => return Some(data),
                Err(reason) => warn!("Preferred font '{}' not available: {}", pref, reason),
            }
        }
    }
    let source = SystemSource::new();
    for family in candidates {
        info!("Attempting to load system font: {}", family);
        if let Ok(handle) =
            source.select_best_match(&[FamilyName::Title(family.to_string())], &Properties::new())
        {
            match handle {
                Handle::Path { path, font_index } => {
                    let key = (path.clone(), font_index);
                    if let Some(cached) = get_cached_system_font(&key) {
                        return Some(cached);
                    }

                    info!("Found system font at: {:?}", path);
                    if let Ok(bytes) = std::fs::read(&path) {
                        let arc = Arc::new(FontData::from_owned(bytes));
                        insert_cached_system_font(key, arc.clone());
                        return Some(arc);
                    }
                }
                Handle::Memory { bytes, font_index } => {
                    let key = (family.to_ascii_lowercase(), font_index);
                    if let Some(cached) = get_cached_memory_font(&key) {
                        return Some(cached);
                    }

                    info!("Found system font in memory ({} bytes)", bytes.len());
                    let arc = Arc::new(FontData::from_owned(bytes.to_vec()));
                    insert_cached_memory_font(key, arc.clone());
                    return Some(arc);
                }
            }
        }
    }
    None
}

/// Validate that raw font bytes are a supported single-font format (TTF or OTF).
///
/// Rejects font collections (.ttc/.otc), Type 1, WOFF/WOFF2, and corrupt data.
fn validate_font_bytes(bytes: &[u8], family_name: &str) -> Result<(), String> {
    if bytes.len() < 4 {
        return Err(format!(
            "Font '{family_name}' file is too small ({} bytes)",
            bytes.len()
        ));
    }

    let magic: [u8; 4] = [bytes[0], bytes[1], bytes[2], bytes[3]];
    match &magic {
        // TrueType single font
        [0x00, 0x01, 0x00, 0x00] => Ok(()),
        // OpenType (CFF) single font
        b"OTTO" => Ok(()),
        // TrueType/OpenType collection — epaint cannot handle font indices
        b"ttcf" => Err(format!(
            "Font '{family_name}' is a .ttc/.otc collection, which is not supported"
        )),
        // WOFF
        b"wOFF" => Err(format!(
            "Font '{family_name}' is WOFF format, which is not supported"
        )),
        // WOFF2
        b"wOF2" => Err(format!(
            "Font '{family_name}' is WOFF2 format, which is not supported"
        )),
        // Type 1 (starts with '%!')
        [0x25, 0x21, ..] => Err(format!(
            "Font '{family_name}' is Type 1 format, which is not supported"
        )),
        _ => Err(format!(
            "Font '{family_name}' has unrecognized format (magic: {:02x} {:02x} {:02x} {:02x})",
            magic[0], magic[1], magic[2], magic[3]
        )),
    }
}

/// Load a specific system font by exact family name.
///
/// Returns `Ok(Arc<FontData>)` on success, or `Err(message)` describing why it failed.
/// Validates font bytes, caches loaded data, and wraps font construction in `catch_unwind` for safety.
pub(super) fn load_system_font_by_name(family_name: &str) -> Result<Arc<FontData>, String> {
    let source = SystemSource::new();

    info!("Attempting to load custom font: {}", family_name);
    let handle = source
        .select_best_match(
            &[FamilyName::Title(family_name.to_string())],
            &Properties::new(),
        )
        .map_err(|_| format!("Font '{family_name}' not found on system"))?;

    match handle {
        Handle::Path { path, font_index } => {
            let key = (path.clone(), font_index);
            if let Some(cached) = get_cached_system_font(&key) {
                return Ok(cached);
            }

            info!("Found custom font at: {:?}", path);
            let raw_bytes = std::fs::read(&path)
                .map_err(|e| format!("Failed to read font file {:?}: {e}", path))?;
            if raw_bytes.is_empty() {
                return Err(format!("Font '{family_name}' file is empty"));
            }
            validate_font_bytes(&raw_bytes, family_name)?;

            let family_owned = family_name.to_string();
            let data = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                FontData::from_owned(raw_bytes)
            }))
            .map_err(|_| {
                format!("Font '{family_owned}' caused a panic during loading — file may be corrupt")
            })?;
            let arc = Arc::new(data);
            insert_cached_system_font(key, arc.clone());
            Ok(arc)
        }
        Handle::Memory { bytes, font_index } => {
            let key = (family_name.to_ascii_lowercase(), font_index);
            if let Some(cached) = get_cached_memory_font(&key) {
                return Ok(cached);
            }

            info!("Found custom font in memory ({} bytes)", bytes.len());
            let raw_bytes = bytes.to_vec();
            if raw_bytes.is_empty() {
                return Err(format!("Font '{family_name}' file is empty"));
            }
            validate_font_bytes(&raw_bytes, family_name)?;

            let family_owned = family_name.to_string();
            let data = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                FontData::from_owned(raw_bytes)
            }))
            .map_err(|_| {
                format!("Font '{family_owned}' caused a panic during loading — file may be corrupt")
            })?;
            let arc = Arc::new(data);
            insert_cached_memory_font(key, arc.clone());
            Ok(arc)
        }
    }
}

/// Ignore whitespace-only custom names so we never attempt to load an empty family (GitHub #133).
#[inline]
pub(super) fn non_empty_custom_font_name(custom_font: Option<&str>) -> Option<&str> {
    custom_font.and_then(|s| {
        let t = s.trim();
        (!t.is_empty()).then_some(t)
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// System Font Enumeration
// ─────────────────────────────────────────────────────────────────────────────

/// Get a list of all available system font family names.
///
/// This function caches the result since font enumeration is expensive.
/// The list is sorted alphabetically and deduplicated.
pub fn list_system_fonts() -> &'static [String] {
    SYSTEM_FONTS_CACHE.get_or_init(|| {
        let mut families = std::collections::HashSet::new();
        let source = SystemSource::new();

        info!("Enumerating system fonts...");

        match source.all_families() {
            Ok(family_names) => {
                for name in family_names {
                    // Filter out internal/system fonts that users typically don't want
                    if !name.starts_with('.')
                        && !name.starts_with("System")
                        && !name.contains("LastResort")
                    {
                        families.insert(name);
                    }
                }
            }
            Err(e) => {
                warn!("Failed to enumerate system fonts: {}", e);
            }
        }

        let mut sorted: Vec<String> = families.into_iter().collect();
        sorted.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));

        info!("Found {} system font families", sorted.len());
        sorted
    })
}

/// Check if a font family name is available on the system.
pub fn is_font_available(family_name: &str) -> bool {
    list_system_fonts()
        .iter()
        .any(|f| f.eq_ignore_ascii_case(family_name))
}

/// System font families commonly used as Nerd Font / Powerline fallbacks.
pub fn nerd_font_candidates() -> &'static [&'static str] {
    &[
        "Symbols Nerd Font Mono",
        "Symbols Nerd Font",
        "JetBrainsMono Nerd Font",
        "JetBrainsMonoNL Nerd Font",
        "Nerd Font",
    ]
}

/// Whether a character belongs to a Unicode private-use area used by
/// Powerline / Nerd Font glyph sets.
pub fn is_nerd_font_glyph(ch: char) -> bool {
    matches!(ch as u32, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD)
}
