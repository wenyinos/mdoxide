//! CJK and complex script detection, configuration tables, and selective font loading.

use egui::{FontData, FontDefinitions, FontFamily};
use log::info;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::cache::{
    insert_complex_script_font_data, source_han_sans_sc_arc, source_han_sans_sc_bold_arc,
    ARABIC_FONTS_LOADED, ARMENIAN_FONTS_LOADED, BENGALI_FONTS_LOADED, CHINESE_SC_FONTS_LOADED,
    CHINESE_TC_FONTS_LOADED, DEVANAGARI_FONTS_LOADED, ETHIOPIC_FONTS_LOADED, GEORGIAN_FONTS_LOADED,
    HEBREW_FONTS_LOADED, JAPANESE_FONTS_LOADED, KOREAN_FONTS_LOADED, OTHER_INDIC_FONTS_LOADED,
    SOUTHEAST_ASIAN_FONTS_LOADED, TAMIL_FONTS_LOADED, THAI_FONTS_LOADED,
};
use super::system::{load_system_font, load_system_font_with_preference};
use super::{
    FONT_ARABIC, FONT_ARMENIAN, FONT_BENGALI, FONT_CJK_JP, FONT_CJK_KR, FONT_CJK_SC,
    FONT_CJK_SC_BOLD, FONT_CJK_TC, FONT_DEVANAGARI, FONT_ETHIOPIC, FONT_GEORGIAN, FONT_HEBREW,
    FONT_INTER, FONT_OTHER_INDIC, FONT_SOUTHEAST_ASIAN, FONT_TAMIL, FONT_THAI,
};
use crate::config::CjkFontPreference;

#[inline]
fn in_range(cp: u32, range: (u32, u32)) -> bool {
    cp >= range.0 && cp <= range.1
}

// ─────────────────────────────────────────────────────────────────────────────
// CJK Script Detection
// ─────────────────────────────────────────────────────────────────────────────

/// CJK scripts that can be detected in text.
/// Used for granular font loading - only load fonts for detected scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CjkScript {
    /// Korean (Hangul)
    Korean,
    /// Japanese (Hiragana, Katakana, or mixed with Kanji)
    Japanese,
    /// Chinese (Simplified or Traditional - uses Han characters)
    Chinese,
}

/// Result of scanning text for CJK scripts.
#[derive(Debug, Clone, Default)]
pub struct CjkScriptDetection {
    /// Korean script detected (Hangul characters)
    pub has_korean: bool,
    /// Japanese script detected (Hiragana or Katakana)
    pub has_japanese: bool,
    /// Han characters detected (shared by Chinese, Japanese Kanji, Korean Hanja)
    pub has_han: bool,
    /// Any CJK detected at all
    pub has_any_cjk: bool,
}

// Unicode ranges for script-specific detection
const HANGUL_SYLLABLES: (u32, u32) = (0xAC00, 0xD7AF);
const HANGUL_JAMO: (u32, u32) = (0x1100, 0x11FF);
const HANGUL_COMPAT_JAMO: (u32, u32) = (0x3130, 0x318F);

const HIRAGANA: (u32, u32) = (0x3040, 0x309F);
const KATAKANA: (u32, u32) = (0x30A0, 0x30FF);
const KATAKANA_EXT: (u32, u32) = (0x31F0, 0x31FF);

const CJK_UNIFIED: (u32, u32) = (0x4E00, 0x9FFF);
const CJK_EXT_A: (u32, u32) = (0x3400, 0x4DBF);
const CJK_COMPAT: (u32, u32) = (0xF900, 0xFAFF);
const CJK_RADICALS: (u32, u32) = (0x2E80, 0x2EFF);
const KANGXI_RADICALS: (u32, u32) = (0x2F00, 0x2FDF);
const CJK_SYMBOLS: (u32, u32) = (0x3000, 0x303F);
const BOPOMOFO: (u32, u32) = (0x3100, 0x312F);

/// Check if a character is Korean (Hangul).
#[inline]
fn is_korean_char(c: char) -> bool {
    let cp = c as u32;
    in_range(cp, HANGUL_SYLLABLES) || in_range(cp, HANGUL_JAMO) || in_range(cp, HANGUL_COMPAT_JAMO)
}

/// Check if a character is uniquely Japanese (Hiragana or Katakana).
#[inline]
fn is_japanese_char(c: char) -> bool {
    let cp = c as u32;
    in_range(cp, HIRAGANA) || in_range(cp, KATAKANA) || in_range(cp, KATAKANA_EXT)
}

/// Check if a character is Han (shared by Chinese, Japanese Kanji, Korean Hanja).
#[inline]
fn is_han_char(c: char) -> bool {
    let cp = c as u32;
    in_range(cp, CJK_UNIFIED)
        || in_range(cp, CJK_EXT_A)
        || in_range(cp, CJK_COMPAT)
        || in_range(cp, CJK_RADICALS)
        || in_range(cp, KANGXI_RADICALS)
        || in_range(cp, BOPOMOFO)
}

/// Check if a character is any CJK character.
#[inline]
pub(crate) fn is_cjk_char(c: char) -> bool {
    let cp = c as u32;
    in_range(cp, CJK_UNIFIED)
        || in_range(cp, HIRAGANA)
        || in_range(cp, KATAKANA)
        || in_range(cp, HANGUL_SYLLABLES)
        || in_range(cp, CJK_EXT_A)
        || in_range(cp, KATAKANA_EXT)
        || in_range(cp, BOPOMOFO)
        || in_range(cp, HANGUL_COMPAT_JAMO)
        || in_range(cp, HANGUL_JAMO)
        || in_range(cp, CJK_COMPAT)
        || in_range(cp, CJK_RADICALS)
        || in_range(cp, KANGXI_RADICALS)
        || in_range(cp, CJK_SYMBOLS)
}

/// Detect which CJK scripts are present in text.
///
/// This function scans text and identifies which specific CJK writing systems are used.
/// This enables loading only the necessary fonts instead of all CJK fonts at once.
///
/// # Script Detection Logic
///
/// - **Korean**: Hangul syllables or Jamo characters
/// - **Japanese**: Hiragana or Katakana characters
/// - **Han/Chinese**: CJK Unified Ideographs (shared by Chinese, Japanese Kanji, Korean Hanja)
///
/// Note: Han characters alone could be any of the three languages. The user's CJK
/// preference setting determines which regional font to use for Han-only text.
pub fn detect_cjk_scripts(text: &str) -> CjkScriptDetection {
    let mut result = CjkScriptDetection::default();

    for c in text.chars() {
        if is_korean_char(c) {
            result.has_korean = true;
            result.has_any_cjk = true;
        } else if is_japanese_char(c) {
            result.has_japanese = true;
            result.has_any_cjk = true;
        } else if is_han_char(c) {
            result.has_han = true;
            result.has_any_cjk = true;
        }

        // Early exit if we've found all script types
        if result.has_korean && result.has_japanese && result.has_han {
            break;
        }
    }

    result
}

/// Check if text contains any CJK characters requiring specialized font support.
///
/// This function efficiently scans text to detect CJK characters (Chinese, Japanese, Korean).
/// Used for lazy loading of CJK fonts - we only load system CJK fonts when needed.
///
/// # Examples
///
/// ```
/// assert!(needs_cjk("你好世界")); // Chinese
/// assert!(needs_cjk("こんにちは")); // Japanese
/// assert!(needs_cjk("안녕하세요")); // Korean
/// assert!(!needs_cjk("Hello World")); // ASCII only
/// assert!(needs_cjk("Hello 世界")); // Mixed text
/// ```
pub fn needs_cjk(text: &str) -> bool {
    text.chars().any(is_cjk_char)
}

// ─────────────────────────────────────────────────────────────────────────────
// Complex Script Detection & Configuration Table
// ─────────────────────────────────────────────────────────────────────────────

// Unicode ranges for complex script detection
const ARABIC: (u32, u32) = (0x0600, 0x06FF);
const ARABIC_SUPPLEMENT: (u32, u32) = (0x0750, 0x077F);
const ARABIC_EXTENDED_A: (u32, u32) = (0x08A0, 0x08FF);
const ARABIC_PRESENTATION_A: (u32, u32) = (0xFB50, 0xFDFF);
const ARABIC_PRESENTATION_B: (u32, u32) = (0xFE70, 0xFEFC);

const BENGALI: (u32, u32) = (0x0980, 0x09FF);
const DEVANAGARI: (u32, u32) = (0x0900, 0x097F);
const DEVANAGARI_EXTENDED: (u32, u32) = (0xA8E0, 0xA8FF);
const THAI: (u32, u32) = (0x0E00, 0x0E7F);
const HEBREW: (u32, u32) = (0x0590, 0x05FF);
const TAMIL: (u32, u32) = (0x0B80, 0x0BFF);
const GEORGIAN: (u32, u32) = (0x10A0, 0x10FF);
const ARMENIAN: (u32, u32) = (0x0530, 0x058F);
const ETHIOPIC: (u32, u32) = (0x1200, 0x137F);

const GUJARATI: (u32, u32) = (0x0A80, 0x0AFF);
const GURMUKHI: (u32, u32) = (0x0A00, 0x0A7F);
const KANNADA: (u32, u32) = (0x0C80, 0x0CFF);
const MALAYALAM: (u32, u32) = (0x0D00, 0x0D7F);
const TELUGU: (u32, u32) = (0x0C00, 0x0C7F);

const MYANMAR: (u32, u32) = (0x1000, 0x109F);
const KHMER: (u32, u32) = (0x1780, 0x17FF);
const SINHALA: (u32, u32) = (0x0D80, 0x0DFF);

/// Result of scanning text for complex (non-Latin, non-CJK) scripts.
#[derive(Debug, Clone, Default)]
pub struct ComplexScriptDetection {
    pub has_arabic: bool,
    pub has_bengali: bool,
    pub has_devanagari: bool,
    pub has_thai: bool,
    pub has_hebrew: bool,
    pub has_tamil: bool,
    pub has_georgian: bool,
    pub has_armenian: bool,
    pub has_ethiopic: bool,
    pub has_other_indic: bool,
    pub has_southeast_asian: bool,
    pub has_any: bool,
}

#[inline]
pub(super) fn is_arabic_char(c: char) -> bool {
    let cp = c as u32;
    in_range(cp, ARABIC)
        || in_range(cp, ARABIC_SUPPLEMENT)
        || in_range(cp, ARABIC_EXTENDED_A)
        || in_range(cp, ARABIC_PRESENTATION_A)
        || in_range(cp, ARABIC_PRESENTATION_B)
}

#[inline]
fn is_bengali_char(c: char) -> bool {
    in_range(c as u32, BENGALI)
}

#[inline]
pub(super) fn is_devanagari_char(c: char) -> bool {
    let cp = c as u32;
    in_range(cp, DEVANAGARI) || in_range(cp, DEVANAGARI_EXTENDED)
}

#[inline]
fn is_thai_char(c: char) -> bool {
    in_range(c as u32, THAI)
}

#[inline]
fn is_hebrew_char(c: char) -> bool {
    in_range(c as u32, HEBREW)
}

#[inline]
fn is_tamil_char(c: char) -> bool {
    in_range(c as u32, TAMIL)
}

#[inline]
fn is_georgian_char(c: char) -> bool {
    in_range(c as u32, GEORGIAN)
}

#[inline]
fn is_armenian_char(c: char) -> bool {
    in_range(c as u32, ARMENIAN)
}

#[inline]
fn is_ethiopic_char(c: char) -> bool {
    in_range(c as u32, ETHIOPIC)
}

#[inline]
fn is_other_indic_char(c: char) -> bool {
    let cp = c as u32;
    in_range(cp, GUJARATI)
        || in_range(cp, GURMUKHI)
        || in_range(cp, KANNADA)
        || in_range(cp, MALAYALAM)
        || in_range(cp, TELUGU)
}

#[inline]
fn is_southeast_asian_char(c: char) -> bool {
    let cp = c as u32;
    in_range(cp, MYANMAR) || in_range(cp, KHMER) || in_range(cp, SINHALA)
}

/// Supported non-Latin, non-CJK complex scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ComplexScript {
    Arabic,
    Hebrew,
    Devanagari,
    Bengali,
    Tamil,
    OtherIndic,
    Thai,
    SoutheastAsian,
    Georgian,
    Armenian,
    Ethiopic,
}

struct ComplexScriptConfig {
    script: ComplexScript,
    font_key: &'static str,
    pref_key: &'static str,
    display_name: &'static str,
    candidates: &'static [&'static str],
    loaded_flag: &'static AtomicBool,
    matcher: fn(char) -> bool,
}

/// Static configuration table ordered by the fallback chain priority.
static COMPLEX_SCRIPT_CONFIGS: &[ComplexScriptConfig] = &[
    ComplexScriptConfig {
        script: ComplexScript::Arabic,
        font_key: FONT_ARABIC,
        pref_key: "arabic",
        display_name: "Arabic",
        candidates: &[
            "Geeza Pro",
            "Al Nile",
            "Arabic Typesetting",
            "Segoe UI",
            "Noto Sans Arabic",
            "Noto Naskh Arabic",
        ],
        loaded_flag: &ARABIC_FONTS_LOADED,
        matcher: is_arabic_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::Hebrew,
        font_key: FONT_HEBREW,
        pref_key: "hebrew",
        display_name: "Hebrew",
        candidates: &[
            "Arial Hebrew",
            "Lucida Grande",
            "David",
            "Segoe UI",
            "Noto Sans Hebrew",
        ],
        loaded_flag: &HEBREW_FONTS_LOADED,
        matcher: is_hebrew_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::Devanagari,
        font_key: FONT_DEVANAGARI,
        pref_key: "devanagari",
        display_name: "Devanagari",
        candidates: &[
            "Devanagari MT",
            "Kohinoor Devanagari",
            "Nirmala UI",
            "Mangal",
            "Noto Sans Devanagari",
        ],
        loaded_flag: &DEVANAGARI_FONTS_LOADED,
        matcher: is_devanagari_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::Bengali,
        font_key: FONT_BENGALI,
        pref_key: "bengali",
        display_name: "Bengali",
        candidates: &[
            "Bangla MN",
            "Bangla Sangam MN",
            "Nirmala UI",
            "Vrinda",
            "Noto Sans Bengali",
        ],
        loaded_flag: &BENGALI_FONTS_LOADED,
        matcher: is_bengali_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::Tamil,
        font_key: FONT_TAMIL,
        pref_key: "tamil",
        display_name: "Tamil",
        candidates: &[
            "Tamil MN",
            "Tamil Sangam MN",
            "Nirmala UI",
            "Latha",
            "Noto Sans Tamil",
        ],
        loaded_flag: &TAMIL_FONTS_LOADED,
        matcher: is_tamil_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::OtherIndic,
        font_key: FONT_OTHER_INDIC,
        pref_key: "other_indic",
        display_name: "Other Indic",
        candidates: &[
            "Nirmala UI",
            "Noto Sans Gujarati",
            "Noto Sans Gurmukhi",
            "Noto Sans Kannada",
            "Noto Sans Malayalam",
            "Noto Sans Telugu",
        ],
        loaded_flag: &OTHER_INDIC_FONTS_LOADED,
        matcher: is_other_indic_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::Thai,
        font_key: FONT_THAI,
        pref_key: "thai",
        display_name: "Thai",
        candidates: &[
            "Thonburi",
            "Sathu",
            "Leelawadee UI",
            "Tahoma",
            "Noto Sans Thai",
        ],
        loaded_flag: &THAI_FONTS_LOADED,
        matcher: is_thai_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::SoutheastAsian,
        font_key: FONT_SOUTHEAST_ASIAN,
        pref_key: "southeast_asian",
        display_name: "Southeast Asian",
        candidates: &[
            "Myanmar MN",
            "Myanmar Text",
            "Noto Sans Myanmar",
            "Noto Sans Khmer",
            "Noto Sans Sinhala",
        ],
        loaded_flag: &SOUTHEAST_ASIAN_FONTS_LOADED,
        matcher: is_southeast_asian_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::Georgian,
        font_key: FONT_GEORGIAN,
        pref_key: "georgian",
        display_name: "Georgian",
        candidates: &["Segoe UI", "Noto Sans Georgian"],
        loaded_flag: &GEORGIAN_FONTS_LOADED,
        matcher: is_georgian_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::Armenian,
        font_key: FONT_ARMENIAN,
        pref_key: "armenian",
        display_name: "Armenian",
        candidates: &["Segoe UI", "Noto Sans Armenian"],
        loaded_flag: &ARMENIAN_FONTS_LOADED,
        matcher: is_armenian_char,
    },
    ComplexScriptConfig {
        script: ComplexScript::Ethiopic,
        font_key: FONT_ETHIOPIC,
        pref_key: "ethiopic",
        display_name: "Ethiopic",
        candidates: &["Kefa", "Nyala", "Noto Sans Ethiopic"],
        loaded_flag: &ETHIOPIC_FONTS_LOADED,
        matcher: is_ethiopic_char,
    },
];

#[inline]
fn is_complex_script_char(c: char) -> bool {
    COMPLEX_SCRIPT_CONFIGS.iter().any(|cfg| (cfg.matcher)(c))
}

/// Detect which complex scripts are present in text.
pub fn detect_complex_scripts(text: &str) -> ComplexScriptDetection {
    let mut result = ComplexScriptDetection::default();

    for c in text.chars() {
        if is_arabic_char(c) {
            result.has_arabic = true;
            result.has_any = true;
        } else if is_bengali_char(c) {
            result.has_bengali = true;
            result.has_any = true;
        } else if is_devanagari_char(c) {
            result.has_devanagari = true;
            result.has_any = true;
        } else if is_thai_char(c) {
            result.has_thai = true;
            result.has_any = true;
        } else if is_hebrew_char(c) {
            result.has_hebrew = true;
            result.has_any = true;
        } else if is_tamil_char(c) {
            result.has_tamil = true;
            result.has_any = true;
        } else if is_georgian_char(c) {
            result.has_georgian = true;
            result.has_any = true;
        } else if is_armenian_char(c) {
            result.has_armenian = true;
            result.has_any = true;
        } else if is_ethiopic_char(c) {
            result.has_ethiopic = true;
            result.has_any = true;
        } else if is_other_indic_char(c) {
            result.has_other_indic = true;
            result.has_any = true;
        } else if is_southeast_asian_char(c) {
            result.has_southeast_asian = true;
            result.has_any = true;
        }

        if result.has_arabic
            && result.has_bengali
            && result.has_devanagari
            && result.has_thai
            && result.has_hebrew
            && result.has_tamil
            && result.has_georgian
            && result.has_armenian
            && result.has_ethiopic
            && result.has_other_indic
            && result.has_southeast_asian
        {
            break;
        }
    }

    result
}

/// Check if text contains any complex script characters requiring specialized font support.
pub fn needs_complex_script_fonts(text: &str) -> bool {
    text.chars().any(is_complex_script_char)
}

/// Detect the first strong complex script in `text` and return its loaded font key.
pub(super) fn first_strong_complex_script_font_key(text: &str) -> Option<&'static str> {
    for c in text.chars() {
        if let Some(cfg) = COMPLEX_SCRIPT_CONFIGS.iter().find(|cfg| (cfg.matcher)(c)) {
            return Some(cfg.font_key);
        }
        if c.is_alphabetic() {
            return None;
        }
    }
    None
}

// ─────────────────────────────────────────────────────────────────────────────
// CJK Font Loading
// ─────────────────────────────────────────────────────────────────────────────

/// Track which CJK fonts were successfully loaded.
#[derive(Default, Clone)]
pub struct CjkFontState {
    pub kr_loaded: bool,
    pub sc_loaded: bool,
    pub tc_loaded: bool,
    pub jp_loaded: bool,
}

impl CjkFontState {
    /// Check if a font key was loaded.
    fn is_loaded(&self, key: &str) -> bool {
        match key {
            FONT_CJK_KR => self.kr_loaded,
            FONT_CJK_SC => self.sc_loaded,
            FONT_CJK_TC => self.tc_loaded,
            FONT_CJK_JP => self.jp_loaded,
            _ => false,
        }
    }

    /// Check if any CJK font is loaded.
    pub fn any_loaded(&self) -> bool {
        self.kr_loaded || self.sc_loaded || self.tc_loaded || self.jp_loaded
    }
}

/// Load Korean system font.
fn load_korean_font() -> Option<Arc<FontData>> {
    // MacOS: Apple SD Gothic Neo
    // Windows: Malgun Gothic
    // Linux: Noto Sans CJK KR, NanumGothic
    let candidates = [
        "Apple SD Gothic Neo",
        "Malgun Gothic",
        "Noto Sans CJK KR",
        "NanumGothic",
    ];
    load_system_font(&candidates)
}

/// Load Japanese system font.
fn load_japanese_font() -> Option<Arc<FontData>> {
    // MacOS: Hiragino Sans, Hiragino Kaku Gothic ProN
    // Windows: Yu Gothic, Meiryo
    // Linux: Noto Sans CJK JP
    let candidates = [
        "Hiragino Sans",
        "Hiragino Kaku Gothic ProN",
        "Yu Gothic",
        "Meiryo",
        "Noto Sans CJK JP",
    ];
    load_system_font(&candidates)
}

/// Load Simplified Chinese system font.
fn load_chinese_sc_font() -> Option<Arc<FontData>> {
    // Always prefer the bundled Simplified-Chinese face.
    //
    // System CJK fonts on Linux are usually the Noto Sans CJK *collection*,
    // whose first face is Japanese; loading the .ttc as a single font therefore
    // renders Japanese glyph variants for shared codepoints. The bundled face
    // is region-correct, so it wins even when a system font is installed.
    log::debug!("Using bundled Source Han Sans SC for Simplified Chinese");
    Some(source_han_sans_sc_arc())
}

/// Load Traditional Chinese system font.
fn load_chinese_tc_font() -> Option<Arc<FontData>> {
    // MacOS: PingFang TC
    // Windows: Microsoft JhengHei
    // Linux: Noto Sans CJK TC
    let candidates = ["PingFang TC", "Microsoft JhengHei", "Noto Sans CJK TC"];
    load_system_font(&candidates)
}

/// Specification of which CJK fonts to load.
#[derive(Debug, Clone, Default)]
pub struct CjkLoadSpec {
    pub load_korean: bool,
    pub load_japanese: bool,
    pub load_chinese_sc: bool,
    pub load_chinese_tc: bool,
}

impl CjkLoadSpec {
    /// Load all CJK fonts.
    pub fn all() -> Self {
        Self {
            load_korean: true,
            load_japanese: true,
            load_chinese_sc: true,
            load_chinese_tc: true,
        }
    }

    /// Build spec from the atomic bools (already-loaded fonts only).
    pub(super) fn from_loaded_flags() -> Self {
        Self {
            load_korean: KOREAN_FONTS_LOADED.load(Ordering::Relaxed),
            load_japanese: JAPANESE_FONTS_LOADED.load(Ordering::Relaxed),
            load_chinese_sc: CHINESE_SC_FONTS_LOADED.load(Ordering::Relaxed),
            load_chinese_tc: CHINESE_TC_FONTS_LOADED.load(Ordering::Relaxed),
        }
    }

    /// Create spec from script detection result and user preference.
    ///
    /// This determines which fonts to load based on what scripts were detected:
    /// - Korean script → load Korean font
    /// - Japanese script (Hiragana/Katakana) → load Japanese font
    /// - Han characters only → load based on user's CJK preference
    ///
    /// IMPORTANT: This also includes any fonts that were previously loaded,
    /// to ensure font family references remain valid when rebuilding.
    pub fn from_detection(detection: &CjkScriptDetection, preference: CjkFontPreference) -> Self {
        // CRITICAL: Include any fonts that were already loaded
        // This prevents crashes when rebuilding fonts after detecting new scripts
        let mut spec = Self::from_loaded_flags();

        // Load Korean if Hangul detected
        if detection.has_korean {
            spec.load_korean = true;
        }

        // Load Japanese if Hiragana/Katakana detected
        if detection.has_japanese {
            spec.load_japanese = true;
        }

        // If Han characters detected, ALWAYS load a Chinese font as fallback.
        // Korean and Japanese fonts don't contain all Han characters, so we need
        // a Chinese font to ensure complete coverage of Han characters.
        // The user's preference determines which Chinese variant to load.
        if detection.has_han {
            match preference {
                CjkFontPreference::Korean => {
                    // User prefers Korean, but still need Chinese for Han coverage
                    spec.load_chinese_sc = true;
                }
                CjkFontPreference::Japanese => {
                    // Japanese fonts have good Han coverage, but add Chinese as backup
                    spec.load_chinese_sc = true;
                }
                CjkFontPreference::SimplifiedChinese | CjkFontPreference::Auto => {
                    spec.load_chinese_sc = true;
                }
                CjkFontPreference::TraditionalChinese => {
                    spec.load_chinese_tc = true;
                }
            }
        }

        spec
    }

    /// Check if any fonts should be loaded.
    pub fn any(&self) -> bool {
        self.load_korean || self.load_japanese || self.load_chinese_sc || self.load_chinese_tc
    }
}

/// Load CJK system fonts based on specification.
///
/// IMPORTANT: This always loads font data for fonts in the spec, because
/// ctx.set_fonts() completely replaces all fonts. The atomic bools track
/// what has been loaded historically for `from_detection` to include
/// previously loaded fonts in new specs.
pub(super) fn load_cjk_fonts_selective(
    fonts: &mut FontDefinitions,
    spec: &CjkLoadSpec,
) -> CjkFontState {
    let mut state = CjkFontState::default();

    if spec.load_korean {
        if let Some(data) = load_korean_font() {
            fonts.font_data.insert(FONT_CJK_KR.to_owned(), data);
            state.kr_loaded = true;
            if !KOREAN_FONTS_LOADED.swap(true, Ordering::Relaxed) {
                info!("Loaded Korean font (first time)");
            }
        }
    }

    if spec.load_japanese {
        if let Some(data) = load_japanese_font() {
            fonts.font_data.insert(FONT_CJK_JP.to_owned(), data);
            state.jp_loaded = true;
            if !JAPANESE_FONTS_LOADED.swap(true, Ordering::Relaxed) {
                info!("Loaded Japanese font (first time)");
            }
        }
    }

    if spec.load_chinese_sc {
        if let Some(data) = load_chinese_sc_font() {
            fonts.font_data.insert(FONT_CJK_SC.to_owned(), data);
            fonts
                .font_data
                .insert(FONT_CJK_SC_BOLD.to_owned(), source_han_sans_sc_bold_arc());
            state.sc_loaded = true;
            if !CHINESE_SC_FONTS_LOADED.swap(true, Ordering::Relaxed) {
                info!("Loaded Simplified Chinese font (first time)");
            }
        }
    }

    if spec.load_chinese_tc {
        if let Some(data) = load_chinese_tc_font() {
            fonts.font_data.insert(FONT_CJK_TC.to_owned(), data);
            state.tc_loaded = true;
            if !CHINESE_TC_FONTS_LOADED.swap(true, Ordering::Relaxed) {
                info!("Loaded Traditional Chinese font (first time)");
            }
        }
    }

    if spec.any() {
        info!(
            "CJK fonts state: KR={}, JP={}, SC={}, TC={}",
            state.kr_loaded, state.jp_loaded, state.sc_loaded, state.tc_loaded
        );
    }

    state
}

/// Add CJK fonts to a font family in the specified order.
pub(super) fn add_cjk_fallbacks(
    fonts: &mut FontDefinitions,
    family: FontFamily,
    cjk_state: &CjkFontState,
    preference: CjkFontPreference,
) {
    let order = preference.font_order();
    let loaded: Vec<&str> = order
        .iter()
        .copied()
        .filter(|key| cjk_state.is_loaded(*key))
        .collect();
    if loaded.is_empty() {
        return;
    }

    let entry = fonts.families.entry(family.clone()).or_default();
    if family == FontFamily::Proportional {
        // Prefer CJK faces over the Latin face for proportional text: their
        // strokes are fuller and read better at small UI sizes.
        let insert_at = entry
            .iter()
            .position(|face| face.as_str() == FONT_INTER)
            .unwrap_or(entry.len());
        for (offset, key) in loaded.into_iter().enumerate() {
            entry.insert(insert_at + offset, key.to_owned());
        }
    } else {
        entry.extend(loaded.into_iter().map(str::to_owned));
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Complex Script Font Loading Infrastructure
// ─────────────────────────────────────────────────────────────────────────────

/// Specification of which complex script fonts to load.
#[derive(Debug, Clone, Default)]
pub struct ComplexScriptLoadSpec {
    pub load_arabic: bool,
    pub load_bengali: bool,
    pub load_devanagari: bool,
    pub load_thai: bool,
    pub load_hebrew: bool,
    pub load_tamil: bool,
    pub load_georgian: bool,
    pub load_armenian: bool,
    pub load_ethiopic: bool,
    pub load_other_indic: bool,
    pub load_southeast_asian: bool,
}

impl ComplexScriptLoadSpec {
    fn is_enabled(&self, script: ComplexScript) -> bool {
        match script {
            ComplexScript::Arabic => self.load_arabic,
            ComplexScript::Bengali => self.load_bengali,
            ComplexScript::Devanagari => self.load_devanagari,
            ComplexScript::Thai => self.load_thai,
            ComplexScript::Hebrew => self.load_hebrew,
            ComplexScript::Tamil => self.load_tamil,
            ComplexScript::Georgian => self.load_georgian,
            ComplexScript::Armenian => self.load_armenian,
            ComplexScript::Ethiopic => self.load_ethiopic,
            ComplexScript::OtherIndic => self.load_other_indic,
            ComplexScript::SoutheastAsian => self.load_southeast_asian,
        }
    }

    /// Create spec from script detection, including already-loaded fonts.
    pub fn from_detection(detection: &ComplexScriptDetection) -> Self {
        let mut spec = Self::from_loaded_flags();

        if detection.has_arabic {
            spec.load_arabic = true;
        }
        if detection.has_bengali {
            spec.load_bengali = true;
        }
        if detection.has_devanagari {
            spec.load_devanagari = true;
        }
        if detection.has_thai {
            spec.load_thai = true;
        }
        if detection.has_hebrew {
            spec.load_hebrew = true;
        }
        if detection.has_tamil {
            spec.load_tamil = true;
        }
        if detection.has_georgian {
            spec.load_georgian = true;
        }
        if detection.has_armenian {
            spec.load_armenian = true;
        }
        if detection.has_ethiopic {
            spec.load_ethiopic = true;
        }
        if detection.has_other_indic {
            spec.load_other_indic = true;
        }
        if detection.has_southeast_asian {
            spec.load_southeast_asian = true;
        }

        spec
    }

    /// Build spec from the atomic bools (already-loaded fonts only).
    pub fn from_loaded_flags() -> Self {
        Self {
            load_arabic: ARABIC_FONTS_LOADED.load(Ordering::Relaxed),
            load_bengali: BENGALI_FONTS_LOADED.load(Ordering::Relaxed),
            load_devanagari: DEVANAGARI_FONTS_LOADED.load(Ordering::Relaxed),
            load_thai: THAI_FONTS_LOADED.load(Ordering::Relaxed),
            load_hebrew: HEBREW_FONTS_LOADED.load(Ordering::Relaxed),
            load_tamil: TAMIL_FONTS_LOADED.load(Ordering::Relaxed),
            load_georgian: GEORGIAN_FONTS_LOADED.load(Ordering::Relaxed),
            load_armenian: ARMENIAN_FONTS_LOADED.load(Ordering::Relaxed),
            load_ethiopic: ETHIOPIC_FONTS_LOADED.load(Ordering::Relaxed),
            load_other_indic: OTHER_INDIC_FONTS_LOADED.load(Ordering::Relaxed),
            load_southeast_asian: SOUTHEAST_ASIAN_FONTS_LOADED.load(Ordering::Relaxed),
        }
    }

    pub fn any(&self) -> bool {
        self.load_arabic
            || self.load_bengali
            || self.load_devanagari
            || self.load_thai
            || self.load_hebrew
            || self.load_tamil
            || self.load_georgian
            || self.load_armenian
            || self.load_ethiopic
            || self.load_other_indic
            || self.load_southeast_asian
    }

    pub(super) fn has_any_unloaded(&self) -> bool {
        COMPLEX_SCRIPT_CONFIGS
            .iter()
            .any(|cfg| self.is_enabled(cfg.script) && !cfg.loaded_flag.load(Ordering::Relaxed))
    }

    pub(super) fn mark_loaded_flags(&self) {
        for cfg in COMPLEX_SCRIPT_CONFIGS {
            if self.is_enabled(cfg.script) {
                cfg.loaded_flag.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// Track which complex script fonts were successfully loaded in a single build.
#[derive(Default, Clone)]
pub(super) struct ComplexScriptFontState {
    loaded_keys: Vec<&'static str>,
}

impl ComplexScriptFontState {
    pub(super) fn any_loaded(&self) -> bool {
        !self.loaded_keys.is_empty()
    }
}

/// Type for per-script font preferences (script_id -> font family name).
pub type ComplexScriptFontPreferences = BTreeMap<String, String>;

/// Load complex script system fonts based on specification.
pub(super) fn load_complex_script_fonts_selective(
    fonts: &mut FontDefinitions,
    spec: &ComplexScriptLoadSpec,
    preferences: Option<&ComplexScriptFontPreferences>,
) -> ComplexScriptFontState {
    let mut state = ComplexScriptFontState::default();

    let pref = |key: &str| -> Option<&str> {
        preferences
            .and_then(|p| p.get(key))
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    };

    for cfg in COMPLEX_SCRIPT_CONFIGS {
        if spec.is_enabled(cfg.script) {
            if let Some(data) = load_system_font_with_preference(pref(cfg.pref_key), cfg.candidates)
            {
                insert_complex_script_font_data(cfg.font_key, data.clone());
                fonts.font_data.insert(cfg.font_key.to_owned(), data);
                state.loaded_keys.push(cfg.font_key);
                if !cfg.loaded_flag.swap(true, Ordering::Relaxed) {
                    info!("Loaded {} font (first time)", cfg.display_name);
                }
            }
        }
    }

    if spec.any() {
        info!("Complex script fonts loaded: {:?}", spec);
    }

    state
}

/// Add loaded complex script fonts to a font family's fallback chain.
pub(super) fn add_complex_script_fallbacks(
    fonts: &mut FontDefinitions,
    family: FontFamily,
    cs_state: &ComplexScriptFontState,
) {
    if cs_state.loaded_keys.is_empty() {
        return;
    }
    let entry = fonts.families.entry(family).or_default();
    for &key in &cs_state.loaded_keys {
        entry.push(key.to_owned());
    }
}
