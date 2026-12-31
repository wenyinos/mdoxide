//! Font management for MDOxide
//!
//! This module handles loading custom fonts with proper bold/italic variants.
//! Fonts are embedded at compile time using `include_bytes!`.
//!
//! ## Font Selection Features
//!
//! - Built-in fonts: Inter (proportional) and JetBrains Mono (monospace)
//! - Custom system font selection via font-kit
//! - CJK regional font preferences for correct glyph variants
//! - Runtime font reloading without restart

// Allow dead code - includes utility functions for font styling that may be
// used for advanced text rendering features
#![allow(dead_code)]

mod cache;
mod definitions;
mod scripts;
mod system;

// ─────────────────────────────────────────────────────────────────────────────
// Font Data - Embedded at compile time
// ─────────────────────────────────────────────────────────────────────────────

// Inter font family (UI/proportional)
pub(crate) const INTER_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
pub(crate) const INTER_BOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-Bold.ttf");
pub(crate) const INTER_ITALIC: &[u8] = include_bytes!("../../assets/fonts/Inter-Italic.ttf");
pub(crate) const INTER_BOLD_ITALIC: &[u8] =
    include_bytes!("../../assets/fonts/Inter-BoldItalic.ttf");

// JetBrains Mono font family (code/monospace)
pub(crate) const JETBRAINS_REGULAR: &[u8] =
    include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf");
pub(crate) const JETBRAINS_BOLD: &[u8] =
    include_bytes!("../../assets/fonts/JetBrainsMono-Bold.ttf");
pub(crate) const JETBRAINS_ITALIC: &[u8] =
    include_bytes!("../../assets/fonts/JetBrainsMono-Italic.ttf");
pub(crate) const JETBRAINS_BOLD_ITALIC: &[u8] =
    include_bytes!("../../assets/fonts/JetBrainsMono-BoldItalic.ttf");

/// Bundled Simplified-Chinese fallback (Source Han Sans SC / Noto Sans CJK SC).
///
/// Subset to GB2312 + Latin + punctuation + kana (~8k glyphs, 3.5 MB) so the
/// binary stays small while covering everyday Chinese text. Rare characters
/// outside GB2312 fall back to the system CJK font when one is installed.
/// The system font is preferred when present; this is the safety net.
pub(crate) const SOURCE_HAN_SANS_SC: &[u8] =
    include_bytes!("../../assets/fonts/SourceHanSansSC-Regular.otf");

/// Bundled bold face of the same family, used whenever bold CJK text is drawn
/// (egui has no synthetic emboldening, so a real bold face is required).
pub(crate) const SOURCE_HAN_SANS_SC_BOLD: &[u8] =
    include_bytes!("../../assets/fonts/SourceHanSansSC-Bold.otf");

// ─────────────────────────────────────────────────────────────────────────────
// Font Family Names
// ─────────────────────────────────────────────────────────────────────────────

/// Custom font family for Inter (proportional UI font)
pub const FONT_INTER: &str = "Inter";
/// Custom font family for Inter Bold
pub const FONT_INTER_BOLD: &str = "Inter-Bold";
/// Custom font family for Inter Italic
pub const FONT_INTER_ITALIC: &str = "Inter-Italic";
/// Custom font family for Inter Bold Italic
pub const FONT_INTER_BOLD_ITALIC: &str = "Inter-BoldItalic";

/// Custom font family for JetBrains Mono (monospace/code font)
pub const FONT_JETBRAINS: &str = "JetBrainsMono";
/// Custom font family for JetBrains Mono Bold
pub const FONT_JETBRAINS_BOLD: &str = "JetBrainsMono-Bold";
/// Custom font family for JetBrains Mono Italic
pub const FONT_JETBRAINS_ITALIC: &str = "JetBrainsMono-Italic";
/// Custom font family for JetBrains Mono Bold Italic
pub const FONT_JETBRAINS_BOLD_ITALIC: &str = "JetBrainsMono-BoldItalic";

/// Phosphor icon font (MIT) for toolbar glyphs — see `egui-phosphor`.
pub(super) const FONT_PHOSPHOR: &str = "phosphor";

/// Keys for dynamically loaded CJK system fonts
pub(super) const FONT_CJK_KR: &str = "CJK_KR";
pub(super) const FONT_CJK_SC: &str = "CJK_SC";
/// Bundled bold Simplified-Chinese face (always present).
pub(super) const FONT_CJK_SC_BOLD: &str = "CJK_SC_Bold";
pub(super) const FONT_CJK_TC: &str = "CJK_TC";
pub(super) const FONT_CJK_JP: &str = "CJK_JP";

/// Keys for dynamically loaded complex script system fonts
pub(super) const FONT_ARABIC: &str = "Arabic";
pub(super) const FONT_BENGALI: &str = "Bengali";
pub(super) const FONT_DEVANAGARI: &str = "Devanagari";
pub(super) const FONT_THAI: &str = "Thai";
pub(super) const FONT_HEBREW: &str = "Hebrew";
pub(super) const FONT_TAMIL: &str = "Tamil";
pub(super) const FONT_GEORGIAN: &str = "Georgian";
pub(super) const FONT_ARMENIAN: &str = "Armenian";
pub(super) const FONT_ETHIOPIC: &str = "Ethiopic";
pub(super) const FONT_OTHER_INDIC: &str = "OtherIndic";
pub(super) const FONT_SOUTHEAST_ASIAN: &str = "SoutheastAsian";

/// Key for custom user-selected font
pub(super) const FONT_CUSTOM: &str = "Custom";
/// Key for the custom font used only by the rendered preview.
pub(super) const FONT_CUSTOM_RENDERED: &str = "CustomRendered";
/// Key for the custom terminal font.
pub(super) const FONT_TERMINAL_CUSTOM: &str = "TerminalCustom";
/// Key for the Nerd Font glyph fallback used by the terminal.
pub(super) const FONT_NERD_FALLBACK: &str = "NerdFontFallback";

// ─────────────────────────────────────────────────────────────────────────────
// Public API Re-exports
// ─────────────────────────────────────────────────────────────────────────────

#[allow(unused_imports)]
pub use cache::{
    are_cjk_fonts_loaded, are_complex_script_fonts_loaded, font_generation, get_loaded_cjk_fonts,
    runtime_font_stats, set_terminal_font_name, FontRuntimeStats,
};

#[allow(unused_imports)]
pub use definitions::{
    check_and_load_cjk_if_needed, check_and_prewarm_if_needed, create_font_definitions,
    create_font_definitions_lazy, create_font_definitions_with_cjk_spec,
    create_font_definitions_with_settings, ensure_cjk_fonts_loaded, get_base_font_family,
    get_rendered_styled_font_family, get_styled_font_family, load_cjk_for_text,
    load_complex_script_fonts_for_text, preload_explicit_cjk_font,
    preload_explicit_cjk_font_with_custom, preload_system_locale_cjk_font, reload_fonts,
    row_height_for_font, setup_fonts, setup_fonts_lazy, setup_fonts_with_settings, styled_font_id,
    terminal_font_id, ttf_bytes_for_font_id_shaping, ttf_bytes_monospace_regular,
    ttf_bytes_proportional_regular,
};
#[allow(unused_imports)]
pub(crate) use definitions::{font_data_for_font_id_shaping, font_data_for_text_shaping};

pub(crate) use scripts::is_cjk_char;
#[allow(unused_imports)]
pub use scripts::{
    detect_cjk_scripts, detect_complex_scripts, needs_cjk, needs_complex_script_fonts,
    CjkFontState, CjkLoadSpec, CjkScript, CjkScriptDetection, ComplexScriptDetection,
    ComplexScriptFontPreferences, ComplexScriptLoadSpec,
};

#[allow(unused_imports)]
pub use system::{
    detect_system_cjk_locale, is_font_available, is_nerd_font_glyph, list_system_fonts,
    nerd_font_candidates,
};

#[cfg(test)]
mod tests {
    use super::definitions::terminal_font_id_with;
    use super::scripts::{is_arabic_char, is_devanagari_char};
    use super::*;
    use crate::config::{CjkFontPreference, EditorFont};
    use egui::{FontFamily, FontId};
    use std::sync::Arc;

    #[test]
    fn test_create_font_definitions() {
        let fonts = create_font_definitions();

        // Check that all font data is loaded
        assert!(fonts.font_data.contains_key(FONT_INTER));
        assert!(fonts.font_data.contains_key(FONT_INTER_BOLD));
        assert!(fonts.font_data.contains_key(FONT_INTER_ITALIC));
        assert!(fonts.font_data.contains_key(FONT_INTER_BOLD_ITALIC));

        assert!(fonts.font_data.contains_key(FONT_JETBRAINS));
        assert!(fonts.font_data.contains_key(FONT_JETBRAINS_BOLD));
        assert!(fonts.font_data.contains_key(FONT_JETBRAINS_ITALIC));
        assert!(fonts.font_data.contains_key(FONT_JETBRAINS_BOLD_ITALIC));

        // Check that font families are set up
        assert!(fonts.families.contains_key(&FontFamily::Proportional));
        assert!(fonts.families.contains_key(&FontFamily::Monospace));
    }

    #[test]
    fn test_get_styled_font_family_inter() {
        // Inter variants
        assert_eq!(
            get_styled_font_family(false, false, &EditorFont::Inter),
            FontFamily::Name(FONT_INTER.into())
        );
        assert_eq!(
            get_styled_font_family(true, false, &EditorFont::Inter),
            FontFamily::Name(FONT_INTER_BOLD.into())
        );
        assert_eq!(
            get_styled_font_family(false, true, &EditorFont::Inter),
            FontFamily::Name(FONT_INTER_ITALIC.into())
        );
        assert_eq!(
            get_styled_font_family(true, true, &EditorFont::Inter),
            FontFamily::Name(FONT_INTER_BOLD_ITALIC.into())
        );
    }

    #[test]
    fn test_get_styled_font_family_jetbrains() {
        // JetBrains Mono variants
        assert_eq!(
            get_styled_font_family(false, false, &EditorFont::JetBrainsMono),
            FontFamily::Name(FONT_JETBRAINS.into())
        );
        assert_eq!(
            get_styled_font_family(true, false, &EditorFont::JetBrainsMono),
            FontFamily::Name(FONT_JETBRAINS_BOLD.into())
        );
        assert_eq!(
            get_styled_font_family(false, true, &EditorFont::JetBrainsMono),
            FontFamily::Name(FONT_JETBRAINS_ITALIC.into())
        );
        assert_eq!(
            get_styled_font_family(true, true, &EditorFont::JetBrainsMono),
            FontFamily::Name(FONT_JETBRAINS_BOLD_ITALIC.into())
        );
    }

    #[test]
    fn test_nerd_font_private_use_ranges() {
        assert!(is_nerd_font_glyph('\u{E0B0}')); // Powerline separator
        assert!(is_nerd_font_glyph('\u{F8FF}')); // BMP private use end
        assert!(is_nerd_font_glyph('\u{F0001}')); // Supplementary PUA-A
        assert!(!is_nerd_font_glyph('A'));
        assert!(!is_nerd_font_glyph('中'));
        assert!(!nerd_font_candidates().is_empty());
    }

    #[test]
    fn test_runtime_font_stats_reports_known_modules() {
        let stats = runtime_font_stats();
        assert!(stats.cjk.iter().all(|name| matches!(
            *name,
            "Korean" | "Japanese" | "Chinese (SC)" | "Chinese (TC)"
        )));
        assert!(stats.complex_scripts.iter().all(|name| !name.is_empty()));
    }

    #[test]
    fn test_terminal_font_id_falls_back_to_monospace() {
        assert_eq!(
            terminal_font_id_with(None, 12.0, false).family,
            FontFamily::Monospace
        );
        assert_eq!(
            terminal_font_id_with(Some("Missing Font"), 12.0, false).family,
            FontFamily::Monospace
        );
        assert_eq!(
            terminal_font_id_with(Some("Custom Mono"), 12.0, true).family,
            FontFamily::Name(FONT_TERMINAL_CUSTOM.into())
        );
    }

    #[test]
    fn test_rendered_font_builtin_matches_editor_family() {
        assert_eq!(
            get_rendered_styled_font_family(false, false, &EditorFont::JetBrainsMono),
            get_styled_font_family(false, false, &EditorFont::JetBrainsMono)
        );
    }

    #[test]
    fn test_rendered_custom_pending_uses_inter_fallback() {
        let pending = EditorFont::Custom(String::new());
        assert_eq!(
            get_rendered_styled_font_family(false, false, &pending),
            get_styled_font_family(false, false, &EditorFont::Inter)
        );
    }

    #[test]
    fn test_get_styled_font_family_custom_pending_uses_inter() {
        let pending = EditorFont::Custom(String::new());
        assert_eq!(
            get_styled_font_family(false, false, &pending),
            get_styled_font_family(false, false, &EditorFont::Inter)
        );
        assert_eq!(
            get_base_font_family(&pending),
            get_base_font_family(&EditorFont::Inter)
        );
    }

    #[test]
    fn test_get_styled_font_family_custom() {
        // Custom font always returns FONT_CUSTOM
        let custom = EditorFont::Custom("Test Font".to_string());
        assert_eq!(
            get_styled_font_family(false, false, &custom),
            FontFamily::Name(FONT_CUSTOM.into())
        );
        assert_eq!(
            get_styled_font_family(true, true, &custom),
            FontFamily::Name(FONT_CUSTOM.into())
        );
    }

    #[test]
    fn test_styled_font_id() {
        let font_id = styled_font_id(16.0, true, false, &EditorFont::Inter);
        assert_eq!(font_id.size, 16.0);
        assert_eq!(font_id.family, FontFamily::Name(FONT_INTER_BOLD.into()));
    }

    #[test]
    fn test_cjk_font_preference_order() {
        // Test that preference returns correct font order
        assert_eq!(
            CjkFontPreference::Korean.font_order(),
            &["CJK_KR", "CJK_SC", "CJK_TC", "CJK_JP"]
        );
        assert_eq!(
            CjkFontPreference::Japanese.font_order(),
            &["CJK_JP", "CJK_KR", "CJK_SC", "CJK_TC"]
        );
        assert_eq!(
            CjkFontPreference::SimplifiedChinese.font_order(),
            &["CJK_SC", "CJK_TC", "CJK_KR", "CJK_JP"]
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // CJK Detection Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_needs_cjk_chinese() {
        // CJK Unified Ideographs (Chinese characters)
        assert!(needs_cjk("你好世界")); // Chinese: Hello World
        assert!(needs_cjk("中文测试")); // Chinese: Chinese test
        assert!(needs_cjk("一")); // U+4E00 - start of CJK Unified Ideographs
        assert!(needs_cjk("龿")); // U+9FFF - near end of CJK Unified Ideographs
    }

    #[test]
    fn test_needs_cjk_japanese() {
        // Hiragana
        assert!(needs_cjk("こんにちは")); // Japanese: Hello
        assert!(needs_cjk("ぁ")); // U+3041 - start of Hiragana
        assert!(needs_cjk("ゟ")); // U+309F - end of Hiragana

        // Katakana
        assert!(needs_cjk("カタカナ")); // Japanese: Katakana
        assert!(needs_cjk("ァ")); // U+30A1 - start of Katakana
        assert!(needs_cjk("ヿ")); // U+30FF - end of Katakana

        // Mixed Japanese
        assert!(needs_cjk("日本語")); // Japanese: Japanese language (uses Kanji)
    }

    #[test]
    fn test_needs_cjk_korean() {
        // Hangul Syllables
        assert!(needs_cjk("안녕하세요")); // Korean: Hello
        assert!(needs_cjk("가")); // U+AC00 - start of Hangul Syllables
        assert!(needs_cjk("힣")); // U+D7A3 - near end of Hangul Syllables
        assert!(needs_cjk("한국어")); // Korean: Korean language
    }

    #[test]
    fn test_needs_cjk_ascii_only() {
        // ASCII/Latin text should NOT need CJK fonts
        assert!(!needs_cjk("Hello World"));
        assert!(!needs_cjk("The quick brown fox"));
        assert!(!needs_cjk(""));
        assert!(!needs_cjk("   "));
        assert!(!needs_cjk("12345"));
        assert!(!needs_cjk("!@#$%^&*()"));
        assert!(!needs_cjk("café résumé naïve")); // Latin with diacritics
    }

    #[test]
    fn test_needs_cjk_mixed_text() {
        // Mixed CJK and ASCII
        assert!(needs_cjk("Hello 世界")); // English + Chinese
        assert!(needs_cjk("Test 테스트")); // English + Korean
        assert!(needs_cjk("Hello こんにちは")); // English + Japanese
        assert!(needs_cjk("- 你好世界")); // Markdown list with Chinese
        assert!(needs_cjk("# Header 标题")); // Markdown header with Chinese
    }

    #[test]
    fn test_needs_cjk_edge_cases() {
        // CJK punctuation and symbols (U+3000-303F)
        assert!(needs_cjk("。")); // CJK full stop
        assert!(needs_cjk("、")); // CJK comma
        assert!(needs_cjk("「」")); // CJK brackets

        // CJK Radicals Supplement (U+2E80-2EFF)
        assert!(needs_cjk("⺀")); // CJK radical

        // Single CJK character in long ASCII text
        assert!(needs_cjk(
            "This is a very long sentence with one Chinese character: 中"
        ));
    }

    #[test]
    fn test_is_cjk_char_boundaries() {
        // Test exact range boundaries
        assert!(is_cjk_char('\u{4E00}')); // CJK Unified Ideographs start
        assert!(is_cjk_char('\u{9FFF}')); // CJK Unified Ideographs end
        assert!(is_cjk_char('\u{3040}')); // Hiragana start
        assert!(is_cjk_char('\u{309F}')); // Hiragana end
        assert!(is_cjk_char('\u{30A0}')); // Katakana start
        assert!(is_cjk_char('\u{30FF}')); // Katakana end
        assert!(is_cjk_char('\u{AC00}')); // Hangul Syllables start
        assert!(is_cjk_char('\u{D7AF}')); // Hangul Syllables end

        // Just outside ranges
        assert!(!is_cjk_char('\u{4DFF}')); // Just before CJK Unified Ideographs
        assert!(!is_cjk_char('\u{A000}')); // Just after CJK Unified Ideographs
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Script Detection Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_detect_korean_script() {
        // Pure Korean text should detect Korean only
        let result = detect_cjk_scripts("안녕하세요");
        assert!(result.has_korean);
        assert!(!result.has_japanese);
        assert!(!result.has_han);
        assert!(result.has_any_cjk);

        // Single Hangul character
        let result = detect_cjk_scripts("가");
        assert!(result.has_korean);
        assert!(!result.has_japanese);
    }

    #[test]
    fn test_detect_japanese_script() {
        // Hiragana only
        let result = detect_cjk_scripts("こんにちは");
        assert!(!result.has_korean);
        assert!(result.has_japanese);
        assert!(!result.has_han);
        assert!(result.has_any_cjk);

        // Katakana only
        let result = detect_cjk_scripts("カタカナ");
        assert!(!result.has_korean);
        assert!(result.has_japanese);
        assert!(!result.has_han);

        // Japanese with Kanji
        let result = detect_cjk_scripts("日本語");
        assert!(!result.has_korean);
        assert!(!result.has_japanese); // No Hiragana/Katakana
        assert!(result.has_han); // Kanji counts as Han
    }

    #[test]
    fn test_detect_chinese_script() {
        // Pure Chinese (Han characters only)
        let result = detect_cjk_scripts("你好世界");
        assert!(!result.has_korean);
        assert!(!result.has_japanese);
        assert!(result.has_han);
        assert!(result.has_any_cjk);
    }

    #[test]
    fn test_detect_mixed_scripts() {
        // Korean + Chinese
        let result = detect_cjk_scripts("한국어 中文");
        assert!(result.has_korean);
        assert!(!result.has_japanese);
        assert!(result.has_han);

        // Japanese + Chinese
        let result = detect_cjk_scripts("こんにちは 你好");
        assert!(!result.has_korean);
        assert!(result.has_japanese);
        assert!(result.has_han);

        // All three scripts
        let result = detect_cjk_scripts("한글 ひらがな 中文");
        assert!(result.has_korean);
        assert!(result.has_japanese);
        assert!(result.has_han);
    }

    #[test]
    fn test_detect_no_cjk() {
        let result = detect_cjk_scripts("Hello World");
        assert!(!result.has_korean);
        assert!(!result.has_japanese);
        assert!(!result.has_han);
        assert!(!result.has_any_cjk);

        let result = detect_cjk_scripts("");
        assert!(!result.has_any_cjk);
    }

    #[test]
    fn test_cjk_load_spec_korean() {
        let detection = CjkScriptDetection {
            has_korean: true,
            has_japanese: false,
            has_han: false,
            has_any_cjk: true,
        };
        let spec = CjkLoadSpec::from_detection(&detection, CjkFontPreference::Auto);
        assert!(spec.load_korean);
        assert!(!spec.load_japanese);
        assert!(!spec.load_chinese_sc);
        assert!(!spec.load_chinese_tc);
    }

    #[test]
    fn test_cjk_load_spec_japanese() {
        let detection = CjkScriptDetection {
            has_korean: false,
            has_japanese: true,
            has_han: false,
            has_any_cjk: true,
        };
        let spec = CjkLoadSpec::from_detection(&detection, CjkFontPreference::Auto);
        assert!(!spec.load_korean);
        assert!(spec.load_japanese);
        assert!(!spec.load_chinese_sc);
        assert!(!spec.load_chinese_tc);
    }

    #[test]
    fn test_cjk_load_spec_han_only_uses_preference() {
        // Han-only always loads a Chinese font for Han character coverage,
        // since Korean/Japanese fonts don't contain all Han characters.
        // The preference determines WHICH Chinese variant to load.
        let detection = CjkScriptDetection {
            has_korean: false,
            has_japanese: false,
            has_han: true,
            has_any_cjk: true,
        };

        // Han only with Korean preference → loads Chinese SC for Han coverage
        let spec = CjkLoadSpec::from_detection(&detection, CjkFontPreference::Korean);
        assert!(
            spec.load_chinese_sc,
            "Korean pref + Han should load Chinese SC for Han coverage"
        );

        // Han only with Japanese preference → loads Chinese SC for Han coverage
        let spec = CjkLoadSpec::from_detection(&detection, CjkFontPreference::Japanese);
        assert!(
            spec.load_chinese_sc,
            "Japanese pref + Han should load Chinese SC for Han coverage"
        );

        // Han only with Simplified Chinese preference
        let spec = CjkLoadSpec::from_detection(&detection, CjkFontPreference::SimplifiedChinese);
        assert!(spec.load_chinese_sc);
        assert!(!spec.load_chinese_tc);

        // Han only with Traditional Chinese preference
        let spec = CjkLoadSpec::from_detection(&detection, CjkFontPreference::TraditionalChinese);
        assert!(spec.load_chinese_tc);
        assert!(!spec.load_chinese_sc);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Complex Script Detection Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_needs_complex_scripts_arabic() {
        assert!(needs_complex_script_fonts("مرحبا"));
        assert!(needs_complex_script_fonts("Hello مرحبا"));
    }

    #[test]
    fn test_needs_complex_scripts_bengali() {
        assert!(needs_complex_script_fonts("বাংলা"));
    }

    #[test]
    fn test_needs_complex_scripts_devanagari() {
        assert!(needs_complex_script_fonts("हिन्दी"));
    }

    #[test]
    fn test_needs_complex_scripts_thai() {
        assert!(needs_complex_script_fonts("สวัสดี"));
    }

    #[test]
    fn test_needs_complex_scripts_hebrew() {
        assert!(needs_complex_script_fonts("שלום"));
    }

    #[test]
    fn test_needs_complex_scripts_tamil() {
        assert!(needs_complex_script_fonts("தமிழ்"));
    }

    #[test]
    fn test_needs_complex_scripts_georgian() {
        assert!(needs_complex_script_fonts("ქართული"));
    }

    #[test]
    fn test_needs_complex_scripts_armenian() {
        assert!(needs_complex_script_fonts("Հայերեն"));
    }

    #[test]
    fn test_needs_complex_scripts_ethiopic() {
        assert!(needs_complex_script_fonts("ኢትዮጵያ"));
    }

    #[test]
    fn test_needs_complex_scripts_other_indic() {
        assert!(needs_complex_script_fonts("ગુજરાતી")); // Gujarati
        assert!(needs_complex_script_fonts("ਪੰਜਾਬੀ")); // Gurmukhi
        assert!(needs_complex_script_fonts("ಕನ್ನಡ")); // Kannada
        assert!(needs_complex_script_fonts("മലയാളം")); // Malayalam
        assert!(needs_complex_script_fonts("తెలుగు")); // Telugu
    }

    #[test]
    fn test_needs_complex_scripts_southeast_asian() {
        assert!(needs_complex_script_fonts("မြန်မာ")); // Myanmar
        assert!(needs_complex_script_fonts("ខ្មែរ")); // Khmer
        assert!(needs_complex_script_fonts("සිංහල")); // Sinhala
    }

    #[test]
    fn test_no_complex_scripts_ascii() {
        assert!(!needs_complex_script_fonts("Hello World"));
        assert!(!needs_complex_script_fonts("café résumé"));
    }

    #[test]
    fn test_no_complex_scripts_cjk() {
        assert!(!needs_complex_script_fonts("你好世界"));
        assert!(!needs_complex_script_fonts("こんにちは"));
        assert!(!needs_complex_script_fonts("안녕하세요"));
    }

    #[test]
    fn test_detect_complex_scripts_multiple() {
        let detection = detect_complex_scripts("Hello مرحبا বাংলা");
        assert!(detection.has_arabic);
        assert!(detection.has_bengali);
        assert!(!detection.has_thai);
        assert!(detection.has_any);
    }

    #[test]
    fn test_detect_complex_scripts_arabic_ranges() {
        // Basic Arabic
        assert!(is_arabic_char('\u{0600}'));
        assert!(is_arabic_char('\u{06FF}'));
        // Arabic Supplement
        assert!(is_arabic_char('\u{0750}'));
        assert!(is_arabic_char('\u{077F}'));
        // Arabic Presentation Forms-A
        assert!(is_arabic_char('\u{FB50}'));
        assert!(is_arabic_char('\u{FDFF}'));
        // Arabic Presentation Forms-B (U+FE70..=U+FEFC; U+FEFF is BOM/ZWNBSP)
        assert!(is_arabic_char('\u{FE70}'));
        assert!(is_arabic_char('\u{FEFC}'));
        assert!(!is_arabic_char('\u{FEFF}'));
        // Not Arabic
        assert!(!is_arabic_char('A'));
        assert!(!is_arabic_char('\u{0500}')); // Cyrillic Supplement
    }

    #[test]
    fn test_detect_complex_scripts_devanagari_ranges() {
        assert!(is_devanagari_char('\u{0900}'));
        assert!(is_devanagari_char('\u{097F}'));
        // Devanagari Extended
        assert!(is_devanagari_char('\u{A8E0}'));
        assert!(is_devanagari_char('\u{A8FF}'));
        assert!(!is_devanagari_char('A'));
    }

    #[test]
    fn test_detect_complex_scripts_none() {
        let detection = detect_complex_scripts("Hello World 123");
        assert!(!detection.has_any);
        assert!(!detection.has_arabic);
        assert!(!detection.has_bengali);
        assert!(!detection.has_devanagari);
        assert!(!detection.has_thai);
        assert!(!detection.has_hebrew);
    }

    #[test]
    fn test_detect_complex_scripts_all_families() {
        let text = "مرحبا বাংলা हिन्दी สวัสดี שלום தமிழ் ქართული Հայերեն ኢትዮጵያ ગુજરાતી မြန်မာ";
        let detection = detect_complex_scripts(text);
        assert!(detection.has_arabic);
        assert!(detection.has_bengali);
        assert!(detection.has_devanagari);
        assert!(detection.has_thai);
        assert!(detection.has_hebrew);
        assert!(detection.has_tamil);
        assert!(detection.has_georgian);
        assert!(detection.has_armenian);
        assert!(detection.has_ethiopic);
        assert!(detection.has_other_indic);
        assert!(detection.has_southeast_asian);
        assert!(detection.has_any);
    }

    #[test]
    fn test_complex_script_does_not_detect_cjk() {
        let detection = detect_complex_scripts("你好世界 こんにちは 안녕하세요");
        assert!(!detection.has_any);
    }

    #[test]
    fn test_lazy_font_definitions_order_and_cjk_bold_deferred() {
        let fonts = create_font_definitions_lazy();
        assert!(!fonts.font_data.contains_key(FONT_CJK_SC_BOLD));

        let prop = fonts.families.get(&FontFamily::Proportional).unwrap();
        assert_eq!(prop.first().map(String::as_str), Some(FONT_INTER));
        // egui_phosphor::add_to_fonts inserts "phosphor" right after the primary font.
        assert_eq!(prop.get(1).map(String::as_str), Some("phosphor"));
        assert_eq!(prop.get(2).map(String::as_str), Some(FONT_JETBRAINS));
        assert!(!prop.iter().any(|name| name == "Ubuntu-Light"));

        let mono = fonts.families.get(&FontFamily::Monospace).unwrap();
        assert_eq!(mono.first().map(String::as_str), Some(FONT_JETBRAINS));
        assert!(!mono.iter().any(|name| name == "Hack"));
    }

    #[test]
    fn test_font_data_for_font_id_shaping_returns_stable_arc() {
        let a = font_data_for_font_id_shaping(&FontId::proportional(14.0));
        let b = font_data_for_font_id_shaping(&FontId::proportional(14.0));
        assert!(Arc::ptr_eq(&a, &b));

        let mono = font_data_for_font_id_shaping(&FontId::monospace(14.0));
        assert!(!Arc::ptr_eq(&a, &mono));
    }
}
