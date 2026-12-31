//! Font data caches, generation counters, and lazy-loading state flags.

use egui::FontData;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use super::{
    INTER_BOLD, INTER_BOLD_ITALIC, INTER_ITALIC, INTER_REGULAR, JETBRAINS_BOLD,
    JETBRAINS_BOLD_ITALIC, JETBRAINS_ITALIC, JETBRAINS_REGULAR, SOURCE_HAN_SANS_SC,
    SOURCE_HAN_SANS_SC_BOLD,
};

/// Cache key for system font files on disk: `(path, font_index)`.
type SystemFontKey = (PathBuf, u32);
/// Cache key for in-memory system fonts: `(lowercase_family_name, font_index)`.
type MemoryFontKey = (String, u32);
/// Thread-safe font data cache keyed by `K`.
type FontCache<K> = OnceLock<RwLock<HashMap<K, Arc<FontData>>>>;

/// Global cache for system font files on disk, keyed by `(path, font_index)`.
static SYSTEM_FONT_CACHE: FontCache<SystemFontKey> = OnceLock::new();

/// Global cache for in-memory system fonts, keyed by `(lowercase_family_name, font_index)`.
static MEMORY_FONT_CACHE: FontCache<MemoryFontKey> = OnceLock::new();

/// Cached `Arc<FontData>` for loaded complex script fonts, keyed by font key (e.g. `FONT_ARABIC`).
static COMPLEX_SCRIPT_FONT_DATA: OnceLock<RwLock<HashMap<&'static str, Arc<FontData>>>> =
    OnceLock::new();

/// Cached font data of the currently loaded custom font, for HarfRust shaping.
static CUSTOM_FONT_BYTES: Mutex<Option<Arc<FontData>>> = Mutex::new(None);

/// Cached font data of the rendered-view custom font, for HarfRust shaping.
static RENDERED_CUSTOM_FONT_BYTES: Mutex<Option<Arc<FontData>>> = Mutex::new(None);

/// Name of the rendered-view custom font, kept across lazy font rebuilds.
static RENDERED_CUSTOM_FONT_NAME: Mutex<Option<String>> = Mutex::new(None);

/// Cached font data of the terminal custom font, for HarfRust shaping.
static TERMINAL_FONT_BYTES: Mutex<Option<Arc<FontData>>> = Mutex::new(None);

/// Name of the terminal custom font, kept across lazy font rebuilds.
static TERMINAL_FONT_NAME: Mutex<Option<String>> = Mutex::new(None);

/// Last error from custom font loading, used to propagate errors from
/// `create_font_definitions_*` back to `reload_fonts`.
static LAST_CUSTOM_FONT_ERROR: Mutex<Option<String>> = Mutex::new(None);

pub(super) fn get_cached_system_font(key: &(PathBuf, u32)) -> Option<Arc<FontData>> {
    let cache = SYSTEM_FONT_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    cache
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(key)
        .cloned()
}

pub(super) fn insert_cached_system_font(key: (PathBuf, u32), data: Arc<FontData>) {
    let cache = SYSTEM_FONT_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    cache
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, data);
}

pub(super) fn get_cached_memory_font(key: &(String, u32)) -> Option<Arc<FontData>> {
    let cache = MEMORY_FONT_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    cache
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(key)
        .cloned()
}

pub(super) fn insert_cached_memory_font(key: (String, u32), data: Arc<FontData>) {
    let cache = MEMORY_FONT_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    cache
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, data);
}

pub(super) fn get_complex_script_font_data(key: &str) -> Option<Arc<FontData>> {
    COMPLEX_SCRIPT_FONT_DATA.get().and_then(|map| {
        map.read()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    })
}

pub(super) fn insert_complex_script_font_data(key: &'static str, data: Arc<FontData>) {
    COMPLEX_SCRIPT_FONT_DATA
        .get_or_init(|| RwLock::new(HashMap::new()))
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, data);
}

pub(super) fn set_custom_font_bytes(data: Option<Arc<FontData>>) {
    *CUSTOM_FONT_BYTES.lock().unwrap_or_else(|e| e.into_inner()) = data;
}

pub(super) fn get_custom_font_bytes() -> Option<Arc<FontData>> {
    CUSTOM_FONT_BYTES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub(super) fn set_rendered_custom_font_bytes(data: Option<Arc<FontData>>) {
    *RENDERED_CUSTOM_FONT_BYTES
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = data;
}

pub(super) fn get_rendered_custom_font_bytes() -> Option<Arc<FontData>> {
    RENDERED_CUSTOM_FONT_BYTES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub(super) fn has_rendered_custom_font_bytes() -> bool {
    RENDERED_CUSTOM_FONT_BYTES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
}

pub(super) fn set_rendered_custom_font_name(name: Option<&str>) {
    *RENDERED_CUSTOM_FONT_NAME
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = name.map(str::to_string);
}

pub(super) fn current_rendered_custom_font_name() -> Option<String> {
    RENDERED_CUSTOM_FONT_NAME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Select the terminal font family (None = JetBrains Mono).
pub fn set_terminal_font_name(name: Option<&str>) {
    *TERMINAL_FONT_NAME.lock().unwrap_or_else(|e| e.into_inner()) = name.map(str::to_string);
}

pub(super) fn current_terminal_font_name() -> Option<String> {
    TERMINAL_FONT_NAME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub(super) fn set_terminal_font_bytes(data: Option<Arc<FontData>>) {
    *TERMINAL_FONT_BYTES
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = data;
}

pub(super) fn get_terminal_font_bytes() -> Option<Arc<FontData>> {
    TERMINAL_FONT_BYTES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub(super) fn has_terminal_font_bytes() -> bool {
    TERMINAL_FONT_BYTES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
}

pub(super) fn set_last_custom_font_error(err: Option<String>) {
    *LAST_CUSTOM_FONT_ERROR
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = err;
}

pub(super) fn take_last_custom_font_error() -> Option<String> {
    LAST_CUSTOM_FONT_ERROR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
}

// ─────────────────────────────────────────────────────────────────────────────
// Per-Language CJK Font Loading State
// ─────────────────────────────────────────────────────────────────────────────

/// Track which CJK font sets have been lazily loaded.
/// Each language can be loaded independently for memory efficiency.
pub(super) static KOREAN_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static JAPANESE_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static CHINESE_SC_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static CHINESE_TC_FONTS_LOADED: AtomicBool = AtomicBool::new(false);

// ─────────────────────────────────────────────────────────────────────────────
// Per-Script Complex Script Font Loading State
// ─────────────────────────────────────────────────────────────────────────────

pub(super) static ARABIC_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static BENGALI_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static DEVANAGARI_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static THAI_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static HEBREW_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static TAMIL_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static GEORGIAN_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static ARMENIAN_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static ETHIOPIC_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static OTHER_INDIC_FONTS_LOADED: AtomicBool = AtomicBool::new(false);
pub(super) static SOUTHEAST_ASIAN_FONTS_LOADED: AtomicBool = AtomicBool::new(false);

/// Check if any CJK fonts have been loaded.
pub fn are_cjk_fonts_loaded() -> bool {
    KOREAN_FONTS_LOADED.load(Ordering::Relaxed)
        || JAPANESE_FONTS_LOADED.load(Ordering::Relaxed)
        || CHINESE_SC_FONTS_LOADED.load(Ordering::Relaxed)
        || CHINESE_TC_FONTS_LOADED.load(Ordering::Relaxed)
}

/// Check which specific CJK font sets are loaded.
pub fn get_loaded_cjk_fonts() -> (bool, bool, bool, bool) {
    (
        KOREAN_FONTS_LOADED.load(Ordering::Relaxed),
        JAPANESE_FONTS_LOADED.load(Ordering::Relaxed),
        CHINESE_SC_FONTS_LOADED.load(Ordering::Relaxed),
        CHINESE_TC_FONTS_LOADED.load(Ordering::Relaxed),
    )
}

/// Check if any complex script fonts have been loaded.
pub fn are_complex_script_fonts_loaded() -> bool {
    ARABIC_FONTS_LOADED.load(Ordering::Relaxed)
        || BENGALI_FONTS_LOADED.load(Ordering::Relaxed)
        || DEVANAGARI_FONTS_LOADED.load(Ordering::Relaxed)
        || THAI_FONTS_LOADED.load(Ordering::Relaxed)
        || HEBREW_FONTS_LOADED.load(Ordering::Relaxed)
        || TAMIL_FONTS_LOADED.load(Ordering::Relaxed)
        || GEORGIAN_FONTS_LOADED.load(Ordering::Relaxed)
        || ARMENIAN_FONTS_LOADED.load(Ordering::Relaxed)
        || ETHIOPIC_FONTS_LOADED.load(Ordering::Relaxed)
        || OTHER_INDIC_FONTS_LOADED.load(Ordering::Relaxed)
        || SOUTHEAST_ASIAN_FONTS_LOADED.load(Ordering::Relaxed)
}

/// Read-only runtime font report for the Stats panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontRuntimeStats {
    pub cjk: Vec<&'static str>,
    pub complex_scripts: Vec<&'static str>,
}

/// Snapshot which optional font families are currently loaded.
pub fn runtime_font_stats() -> FontRuntimeStats {
    let mut stats = FontRuntimeStats::default();
    for (loaded, name) in [
        (KOREAN_FONTS_LOADED.load(Ordering::Relaxed), "Korean"),
        (JAPANESE_FONTS_LOADED.load(Ordering::Relaxed), "Japanese"),
        (
            CHINESE_SC_FONTS_LOADED.load(Ordering::Relaxed),
            "Chinese (SC)",
        ),
        (
            CHINESE_TC_FONTS_LOADED.load(Ordering::Relaxed),
            "Chinese (TC)",
        ),
    ] {
        if loaded {
            stats.cjk.push(name);
        }
    }
    for (loaded, name) in [
        (ARABIC_FONTS_LOADED.load(Ordering::Relaxed), "Arabic"),
        (BENGALI_FONTS_LOADED.load(Ordering::Relaxed), "Bengali"),
        (
            DEVANAGARI_FONTS_LOADED.load(Ordering::Relaxed),
            "Devanagari",
        ),
        (THAI_FONTS_LOADED.load(Ordering::Relaxed), "Thai"),
        (HEBREW_FONTS_LOADED.load(Ordering::Relaxed), "Hebrew"),
        (TAMIL_FONTS_LOADED.load(Ordering::Relaxed), "Tamil"),
        (GEORGIAN_FONTS_LOADED.load(Ordering::Relaxed), "Georgian"),
        (ARMENIAN_FONTS_LOADED.load(Ordering::Relaxed), "Armenian"),
        (ETHIOPIC_FONTS_LOADED.load(Ordering::Relaxed), "Ethiopic"),
        (
            OTHER_INDIC_FONTS_LOADED.load(Ordering::Relaxed),
            "Other Indic",
        ),
        (
            SOUTHEAST_ASIAN_FONTS_LOADED.load(Ordering::Relaxed),
            "Southeast Asian",
        ),
    ] {
        if loaded {
            stats.complex_scripts.push(name);
        }
    }
    stats
}

// ─────────────────────────────────────────────────────────────────────────────
// Font Generation & Pre-warming Flag
// ─────────────────────────────────────────────────────────────────────────────

/// Font generation counter - increments whenever fonts are set up or changed.
/// Used to invalidate galley caches that may have been built with missing glyphs
/// before the font atlas was fully populated.
static FONT_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Flag indicating that font atlas pre-warming is needed on the next frame.
/// This is set during font setup and cleared after pre-warming is complete.
static NEEDS_PREWARM: AtomicBool = AtomicBool::new(false);

/// Get the current font generation counter.
///
/// This value changes whenever fonts are set up or reloaded. Use this in
/// galley cache keys to ensure cached galleys are invalidated when fonts change.
/// This is especially important for characters that may not be in the initial
/// font atlas (like box-drawing characters) which would render as squares
/// until the atlas is populated.
pub fn font_generation() -> u64 {
    FONT_GENERATION.load(Ordering::Relaxed)
}

/// Increment the font generation counter.
///
/// Called internally whenever ctx.set_fonts() is called.
pub(super) fn bump_font_generation() {
    let gen = FONT_GENERATION.fetch_add(1, Ordering::Relaxed);
    log::info!("Font generation bumped to {}", gen + 1);
}

/// Schedule font atlas pre-warming for the next frame.
///
/// Pre-warming cannot happen during font setup because ctx.fonts() is not
/// available until after the first Context::run() call.
pub(super) fn schedule_prewarm() {
    NEEDS_PREWARM.store(true, Ordering::Relaxed);
}

pub(super) fn take_needs_prewarm() -> bool {
    NEEDS_PREWARM.swap(false, Ordering::Relaxed)
}

// ─────────────────────────────────────────────────────────────────────────────
// Static Bundled FontData Cache (Arc<FontData> zero-copy reuse)
// ─────────────────────────────────────────────────────────────────────────────

macro_rules! cached_static_font {
    ($fn_name:ident, $bytes:expr) => {
        pub(super) fn $fn_name() -> Arc<FontData> {
            static CELL: OnceLock<Arc<FontData>> = OnceLock::new();
            CELL.get_or_init(|| Arc::new(FontData::from_static($bytes)))
                .clone()
        }
    };
}

cached_static_font!(inter_regular_arc, INTER_REGULAR);
cached_static_font!(inter_bold_arc, INTER_BOLD);
cached_static_font!(inter_italic_arc, INTER_ITALIC);
cached_static_font!(inter_bold_italic_arc, INTER_BOLD_ITALIC);
cached_static_font!(jetbrains_regular_arc, JETBRAINS_REGULAR);
cached_static_font!(jetbrains_bold_arc, JETBRAINS_BOLD);
cached_static_font!(jetbrains_italic_arc, JETBRAINS_ITALIC);
cached_static_font!(jetbrains_bold_italic_arc, JETBRAINS_BOLD_ITALIC);
cached_static_font!(source_han_sans_sc_arc, SOURCE_HAN_SANS_SC);
cached_static_font!(source_han_sans_sc_bold_arc, SOURCE_HAN_SANS_SC_BOLD);
