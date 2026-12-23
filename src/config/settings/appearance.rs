//! Language, typography, theme, font, and layout appearance settings.

use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Language Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Available UI languages for the application.
///
/// Each variant corresponds to a locale file in the `locales/` directory.
/// The language code follows BCP 47 format (e.g., "en", "zh-CN").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// English (default)
    #[default]
    #[serde(rename = "en")]
    English,
    /// Simplified Chinese (简体中文)
    #[serde(rename = "zh-Hans")]
    ChineseSimplified,
    /// German (Deutsch)
    #[serde(rename = "de")]
    German,
    /// Spanish (Español)
    #[serde(rename = "es")]
    Spanish,
    /// Japanese (日本語)
    #[serde(rename = "ja")]
    Japanese,
}

impl Language {
    /// Get the locale code for rust-i18n (e.g., "en", "zh_Hans").
    pub fn locale_code(&self) -> &'static str {
        match self {
            Language::English => "en",
            Language::ChineseSimplified => "zh_Hans",
            Language::German => "de",
            Language::Spanish => "es",
            Language::Japanese => "ja",
        }
    }

    /// Get the native display name (e.g., "English", "简体中文").
    pub fn native_name(&self) -> &'static str {
        match self {
            Language::English => "English",
            Language::ChineseSimplified => "简体中文",
            Language::German => "Deutsch",
            Language::Spanish => "Español",
            Language::Japanese => "日本語",
        }
    }

    /// Latin-only name for use in the language selector dropdown.
    /// Avoids loading CJK fonts just to render the selector; always legible.
    pub fn selector_display_name(&self) -> &'static str {
        match self {
            Language::English => "English",
            Language::ChineseSimplified => "Chinese (Simplified)",
            Language::German => "German",
            Language::Spanish => "Spanish",
            Language::Japanese => "Japanese",
        }
    }

    /// Returns the CJK font needed for this language's UI, if any.
    ///
    /// When the user switches to a CJK language, the UI labels (from i18n)
    /// contain CJK characters that require the corresponding font to be loaded.
    /// Returns `None` for non-CJK languages (English, German, etc.).
    pub fn required_cjk_font(&self) -> Option<CjkFontPreference> {
        match self {
            Language::ChineseSimplified => Some(CjkFontPreference::SimplifiedChinese),
            Language::Japanese => Some(CjkFontPreference::Japanese),
            _ => None,
        }
    }

    /// Get all available languages.
    pub fn all() -> &'static [Language] {
        &[
            Language::English,
            Language::ChineseSimplified,
            Language::German,
            Language::Spanish,
            Language::Japanese,
        ]
    }

    /// Try to match a system locale code to an available language.
    ///
    /// Accepts various locale formats:
    /// - Full locale: "en-US", "en_US", "zh-CN", "zh_CN"
    /// - Language only: "en", "zh"
    /// - Case-insensitive matching
    ///
    /// Returns `None` if no matching language is available.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// assert_eq!(Language::from_locale_code("en-US"), Some(Language::English));
    /// assert_eq!(Language::from_locale_code("en"), Some(Language::English));
    /// assert_eq!(Language::from_locale_code("zh-CN"), Some(Language::ChineseSimplified));
    /// assert_eq!(Language::from_locale_code("unknown"), None);
    /// ```
    pub fn from_locale_code(locale: &str) -> Option<Language> {
        // Normalize: lowercase and replace underscore with hyphen
        let normalized = locale.to_lowercase().replace('_', "-");

        // Extract the primary language tag (before the first hyphen)
        let primary_lang = normalized.split('-').next().unwrap_or(&normalized);

        // Match against available languages
        match primary_lang {
            "en" => Some(Language::English),
            "zh" => Some(Language::ChineseSimplified),
            "de" => Some(Language::German),
            "es" => Some(Language::Spanish),
            "ja" => Some(Language::Japanese),
            _ => None,
        }
    }

    /// Detect the best language based on system locale.
    ///
    /// Uses `sys_locale::get_locale()` to detect the system's preferred language,
    /// then maps it to an available `Language` variant. Falls back to English
    /// if the system locale is unavailable or not supported.
    ///
    /// This should only be called on first run (when no config exists) to avoid
    /// overriding user preferences.
    pub fn from_system_locale() -> Language {
        sys_locale::get_locale()
            .and_then(|locale| {
                log::debug!("Detected system locale: {}", locale);
                Self::from_locale_code(&locale)
            })
            .unwrap_or_else(|| {
                log::debug!("No matching language for system locale, defaulting to English");
                Language::English
            })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// CJK Paragraph Indentation
// ─────────────────────────────────────────────────────────────────────────────

/// Paragraph indentation setting for CJK typography.
///
/// In Chinese/Japanese writing conventions, paragraphs traditionally begin with
/// indentation. Chinese uses 2 full-width spaces (2em), Japanese uses 1 full-width
/// space (1em). This setting applies text-indent styling to paragraphs in
/// Rendered/Preview mode and HTML export.
/// Reference: GitHub Issue #20
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ParagraphIndent {
    /// No indentation (default)
    #[default]
    Off,
    /// Chinese convention: 2em (2 full-width characters)
    #[serde(rename = "chinese")]
    Chinese,
    /// Japanese convention: 1em (1 full-width character)
    #[serde(rename = "japanese")]
    Japanese,
    /// Custom em value (stored as tenths for precision, e.g., 15 = 1.5em)
    #[serde(rename = "custom")]
    Custom(u8),
}

impl ParagraphIndent {
    /// Get the display name for UI.
    pub fn display_name(&self) -> &'static str {
        match self {
            ParagraphIndent::Off => "Off",
            ParagraphIndent::Chinese => "Chinese (2em)",
            ParagraphIndent::Japanese => "Japanese (1em)",
            ParagraphIndent::Custom(_) => "Custom",
        }
    }

    /// Get a description of the setting.
    pub fn description(&self) -> &'static str {
        match self {
            ParagraphIndent::Off => "No paragraph indentation",
            ParagraphIndent::Chinese => "Two full-width characters indent",
            ParagraphIndent::Japanese => "One full-width character indent",
            ParagraphIndent::Custom(_) => "Custom em value",
        }
    }

    /// Get all preset options (excludes Custom).
    pub fn presets() -> &'static [ParagraphIndent] {
        &[
            ParagraphIndent::Off,
            ParagraphIndent::Chinese,
            ParagraphIndent::Japanese,
        ]
    }

    /// Get the indentation value in em units.
    ///
    /// Returns `None` for `Off` (no indentation).
    pub fn to_em(&self) -> Option<f32> {
        match self {
            ParagraphIndent::Off => None,
            ParagraphIndent::Chinese => Some(2.0),
            ParagraphIndent::Japanese => Some(1.0),
            ParagraphIndent::Custom(tenths) => Some(*tenths as f32 / 10.0),
        }
    }

    /// Get the indentation value in pixels given a font size.
    ///
    /// Returns `None` for `Off` (no indentation).
    pub fn to_pixels(&self, font_size: f32) -> Option<f32> {
        self.to_em().map(|em| em * font_size)
    }

    /// Check if this is a custom setting.
    pub fn is_custom(&self) -> bool {
        matches!(self, ParagraphIndent::Custom(_))
    }

    /// Get the custom value in tenths of em, if any.
    pub fn custom_value(&self) -> Option<u8> {
        if let ParagraphIndent::Custom(tenths) = self {
            Some(*tenths)
        } else {
            None
        }
    }

    /// Get CSS text-indent value string.
    ///
    /// Returns `None` for `Off`.
    pub fn to_css(&self) -> Option<String> {
        self.to_em().map(|em| format!("{}em", em))
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Header Spacing Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Vertical spacing between markdown headers (H1-H6) in rendered view.
///
/// Controls top margin (before heading) and bottom margin (after heading)
/// to customize visual density of the document outline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum HeaderSpacing {
    /// Minimal spacing - compact layout
    Compact,
    /// Standard spacing (default)
    #[default]
    Normal,
    /// Generous spacing - relaxed layout
    Relaxed,
}

impl HeaderSpacing {
    /// Get the display name for UI.
    pub fn display_name(&self) -> &'static str {
        match self {
            HeaderSpacing::Compact => "Compact",
            HeaderSpacing::Normal => "Normal",
            HeaderSpacing::Relaxed => "Relaxed",
        }
    }

    /// Get a description of the setting.
    pub fn description(&self) -> &'static str {
        match self {
            HeaderSpacing::Compact => "Less space between headers",
            HeaderSpacing::Normal => "Standard spacing between headers",
            HeaderSpacing::Relaxed => "More space between headers",
        }
    }

    /// Get all preset options.
    pub fn presets() -> &'static [HeaderSpacing] {
        &[
            HeaderSpacing::Compact,
            HeaderSpacing::Normal,
            HeaderSpacing::Relaxed,
        ]
    }

    /// Get (top_margin, bottom_margin) in pixels for a heading level.
    /// `level` is 1 for H1, 2 for H2, etc. Base values for Normal: H1 (8,0), H2 (6,0), others (4,0).
    pub fn margins_for_level(&self, level: u8) -> (f32, f32) {
        let (base_top, base_bottom) = match level {
            1 => (8.0, 0.0),
            2 => (6.0, 0.0),
            _ => (4.0, 0.0),
        };
        match self {
            HeaderSpacing::Compact => (base_top * 0.5, 0.0),
            HeaderSpacing::Normal => (base_top, base_bottom),
            HeaderSpacing::Relaxed => (
                base_top * 1.5,
                match level {
                    1 => 6.0,
                    2 => 4.0,
                    _ => 2.0,
                },
            ),
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Maximum Line Width Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Maximum line width setting for the editor.
///
/// Controls the maximum width of text content in the editor. When enabled,
/// text is constrained to the specified width and centered in the viewport.
/// This applies to Raw, Rendered, Split, and Zen mode views.
/// Reference: GitHub Issue #15
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MaxLineWidth {
    /// Adaptive width: 70% of the available viewport, clamped to 720-1200 px
    #[default]
    Auto,
    /// No width limit
    Off,
    /// 80 characters (traditional terminal width)
    #[serde(rename = "80")]
    Col80,
    /// 100 characters (comfortable reading width)
    #[serde(rename = "100")]
    Col100,
    /// 120 characters (wide monitors)
    #[serde(rename = "120")]
    Col120,
    /// Custom pixel width
    #[serde(rename = "custom")]
    Custom(u32),
}

impl MaxLineWidth {
    /// Minimum column width used by [`MaxLineWidth::Auto`].
    pub const MIN_AUTO_WIDTH: f32 = 720.0;
    /// Maximum column width used by [`MaxLineWidth::Auto`].
    pub const MAX_AUTO_WIDTH: f32 = 1200.0;
    /// Fraction of the available viewport used by [`MaxLineWidth::Auto`].
    const AUTO_WIDTH_RATIO: f32 = 0.7;

    /// Get the display name for UI.
    pub fn display_name(&self) -> &'static str {
        match self {
            MaxLineWidth::Auto => "Auto",
            MaxLineWidth::Off => "Off",
            MaxLineWidth::Col80 => "80 characters",
            MaxLineWidth::Col100 => "100 characters",
            MaxLineWidth::Col120 => "120 characters",
            MaxLineWidth::Custom(_) => "Custom",
        }
    }

    /// Get a description of the setting.
    pub fn description(&self) -> &'static str {
        match self {
            MaxLineWidth::Auto => "70% of window width (720-1200 px)",
            MaxLineWidth::Off => "No width limit",
            MaxLineWidth::Col80 => "Traditional terminal width",
            MaxLineWidth::Col100 => "Comfortable reading width",
            MaxLineWidth::Col120 => "Wide monitor width",
            MaxLineWidth::Custom(_) => "Custom pixel width",
        }
    }

    /// Get all preset width options (excludes Custom).
    pub fn presets() -> &'static [MaxLineWidth] {
        &[
            MaxLineWidth::Auto,
            MaxLineWidth::Off,
            MaxLineWidth::Col80,
            MaxLineWidth::Col100,
            MaxLineWidth::Col120,
        ]
    }

    /// Resolve the column width for a given viewport.
    ///
    /// `Auto` scales with the viewport (70%, clamped to 720-1200 px); all other
    /// variants return their fixed width. Returns `None` for `Off` (no limit).
    pub fn resolve_width(&self, available_width: f32, char_width: f32) -> Option<f32> {
        match self {
            MaxLineWidth::Auto => Some(
                (available_width * Self::AUTO_WIDTH_RATIO)
                    .clamp(Self::MIN_AUTO_WIDTH, Self::MAX_AUTO_WIDTH),
            ),
            other => other.to_pixels(char_width),
        }
    }

    /// Convert to pixel width given a font's approximate character width.
    ///
    /// Returns `None` for `Off` (no limit) and `Auto` (viewport-dependent).
    pub fn to_pixels(&self, char_width: f32) -> Option<f32> {
        match self {
            MaxLineWidth::Auto | MaxLineWidth::Off => None,
            MaxLineWidth::Col80 => Some(char_width * 80.0),
            MaxLineWidth::Col100 => Some(char_width * 100.0),
            MaxLineWidth::Col120 => Some(char_width * 120.0),
            MaxLineWidth::Custom(px) => Some(*px as f32),
        }
    }

    /// Check if this is a custom width setting.
    pub fn is_custom(&self) -> bool {
        matches!(self, MaxLineWidth::Custom(_))
    }

    /// Get the custom pixel value, if any.
    pub fn custom_value(&self) -> Option<u32> {
        if let MaxLineWidth::Custom(px) = self {
            Some(*px)
        } else {
            None
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Log Level Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Available log levels for controlling runtime log filtering.
///
/// Controls the verbosity of log output. Default is `Warn`.
/// Reference: GitHub Issue #11
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Most verbose - shows all debug messages
    Debug,
    /// Informational messages and above
    Info,
    /// Warnings and errors only (default)
    #[default]
    Warn,
    /// Errors only
    Error,
    /// Disable all logging
    Off,
}

impl LogLevel {
    /// Get the display name for the log level.
    pub fn display_name(&self) -> &'static str {
        match self {
            LogLevel::Debug => "Debug",
            LogLevel::Info => "Info",
            LogLevel::Warn => "Warn",
            LogLevel::Error => "Error",
            LogLevel::Off => "Off",
        }
    }

    /// Get a description of the log level.
    pub fn description(&self) -> &'static str {
        match self {
            LogLevel::Debug => "Most verbose, shows all debug messages",
            LogLevel::Info => "Informational messages and above",
            LogLevel::Warn => "Warnings and errors only (default)",
            LogLevel::Error => "Errors only",
            LogLevel::Off => "Disable all logging",
        }
    }

    /// Get all available log levels.
    pub fn all() -> &'static [LogLevel] {
        &[
            LogLevel::Debug,
            LogLevel::Info,
            LogLevel::Warn,
            LogLevel::Error,
            LogLevel::Off,
        ]
    }

    /// Convert to log::LevelFilter for env_logger initialization.
    pub fn to_level_filter(&self) -> log::LevelFilter {
        match self {
            LogLevel::Debug => log::LevelFilter::Debug,
            LogLevel::Info => log::LevelFilter::Info,
            LogLevel::Warn => log::LevelFilter::Warn,
            LogLevel::Error => log::LevelFilter::Error,
            LogLevel::Off => log::LevelFilter::Off,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Theme Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Available color themes for the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Light,
    Dark,
    System,
    /// Zed's “Duskfox - blurred” palette with translucent surfaces.
    #[serde(rename = "duskfox-blurred")]
    DuskfoxBlurred,
}

// ─────────────────────────────────────────────────────────────────────────────
// Font Family Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Available font families for the editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EditorFont {
    /// Inter - Modern, clean UI font (default)
    #[default]
    Inter,
    /// JetBrains Mono - Monospace font, good for code-heavy documents
    JetBrainsMono,
    /// Custom system font selected by user
    #[serde(rename = "custom")]
    Custom(String),
}

impl EditorFont {
    /// Get the display name for the font.
    pub fn display_name(&self) -> String {
        match self {
            EditorFont::Inter => "Inter".to_string(),
            EditorFont::JetBrainsMono => "JetBrains Mono".to_string(),
            EditorFont::Custom(name) => name.clone(),
        }
    }

    /// Get a description of the font.
    pub fn description(&self) -> &'static str {
        match self {
            EditorFont::Inter => "Modern, clean proportional font",
            EditorFont::JetBrainsMono => "Monospace font for code",
            EditorFont::Custom(_) => "Custom system font",
        }
    }

    /// Get the built-in font options (excluding Custom).
    pub fn builtin_fonts() -> &'static [EditorFont] {
        // Note: We use a static slice, so Custom can't be included here
        &[EditorFont::Inter, EditorFont::JetBrainsMono]
    }

    /// Check if this is a custom font.
    pub fn is_custom(&self) -> bool {
        matches!(self, EditorFont::Custom(_))
    }

    /// Get the custom font name if this is a custom font.
    ///
    /// Returns `None` when the user chose **Custom** but has not picked a family yet
    /// (`Custom("")`), or when the name is whitespace-only — load paths should treat that
    /// like no custom font (Inter until a real family is chosen). See GitHub #133.
    pub fn custom_name(&self) -> Option<&str> {
        match self {
            EditorFont::Custom(name) => {
                let t = name.trim();
                (!t.is_empty()).then_some(t)
            }
            _ => None,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// CJK Font Preference Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// CJK font preference for regional glyph variants.
///
/// Different CJK regions use different glyph variants for the same Unicode
/// code points. This setting controls which regional font takes priority
/// in the font fallback chain.
///
/// Reference: GitHub Issue #15
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CjkFontPreference {
    /// Auto-detect based on system locale (default)
    #[default]
    Auto,
    /// Korean (Hangul) - Malgun Gothic, Apple SD Gothic Neo, NanumGothic
    Korean,
    /// Simplified Chinese - Microsoft YaHei, PingFang SC, Noto Sans CJK SC
    SimplifiedChinese,
    /// Traditional Chinese - Microsoft JhengHei, PingFang TC, Noto Sans CJK TC
    TraditionalChinese,
    /// Japanese - Yu Gothic, Hiragino Sans, Meiryo
    Japanese,
}

impl CjkFontPreference {
    /// Get the display name for the preference (may include native script).
    pub fn display_name(&self) -> &'static str {
        match self {
            CjkFontPreference::Auto => "Auto (System Locale)",
            CjkFontPreference::Korean => "Korean (한국어)",
            CjkFontPreference::SimplifiedChinese => "Simplified Chinese (简体中文)",
            CjkFontPreference::TraditionalChinese => "Traditional Chinese (繁體中文)",
            CjkFontPreference::Japanese => "Japanese (日本語)",
        }
    }

    /// Latin-only name for use in the CJK preference dropdown.
    /// Avoids loading CJK fonts just to render the selector; always legible.
    pub fn selector_display_name(&self) -> &'static str {
        match self {
            CjkFontPreference::Auto => "Auto (System Locale)",
            CjkFontPreference::Korean => "Korean (Hangul)",
            CjkFontPreference::SimplifiedChinese => "Simplified Chinese",
            CjkFontPreference::TraditionalChinese => "Traditional Chinese",
            CjkFontPreference::Japanese => "Japanese",
        }
    }

    /// Get a description of the preference.
    pub fn description(&self) -> &'static str {
        match self {
            CjkFontPreference::Auto => "Use system locale to determine CJK font priority",
            CjkFontPreference::Korean => "Prioritize Korean glyph variants",
            CjkFontPreference::SimplifiedChinese => "Prioritize Simplified Chinese glyph variants",
            CjkFontPreference::TraditionalChinese => {
                "Prioritize Traditional Chinese glyph variants"
            }
            CjkFontPreference::Japanese => "Prioritize Japanese glyph variants",
        }
    }

    /// Get all available preferences.
    pub fn all() -> &'static [CjkFontPreference] {
        &[
            CjkFontPreference::Auto,
            CjkFontPreference::Korean,
            CjkFontPreference::SimplifiedChinese,
            CjkFontPreference::TraditionalChinese,
            CjkFontPreference::Japanese,
        ]
    }

    /// Get the font family order based on preference.
    ///
    /// Returns the CJK font keys in priority order for the font fallback chain.
    pub fn font_order(&self) -> &'static [&'static str] {
        match self {
            CjkFontPreference::Auto => &["CJK_KR", "CJK_SC", "CJK_TC", "CJK_JP"],
            CjkFontPreference::Korean => &["CJK_KR", "CJK_SC", "CJK_TC", "CJK_JP"],
            CjkFontPreference::SimplifiedChinese => &["CJK_SC", "CJK_TC", "CJK_KR", "CJK_JP"],
            CjkFontPreference::TraditionalChinese => &["CJK_TC", "CJK_SC", "CJK_KR", "CJK_JP"],
            CjkFontPreference::Japanese => &["CJK_JP", "CJK_KR", "CJK_SC", "CJK_TC"],
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// View Mode Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Editor view modes for markdown editing.
///
/// Three modes are available:
/// - `Raw`: Plain markdown text editing using a standard text editor
/// - `Rendered`: WYSIWYG editing with rendered markdown elements
/// - `Split`: Side-by-side split view with raw editor on left and preview on right
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    /// Raw markdown text editing (plain TextEdit)
    #[default]
    Raw,
    /// WYSIWYG rendered editing (MarkdownEditor)
    Rendered,
    /// Split view: raw editor (left) + rendered preview (right)
    Split,
}

impl ViewMode {
    /// Cycle through view modes: Raw → Split → Rendered → Raw
    pub fn toggle(&self) -> Self {
        match self {
            ViewMode::Raw => ViewMode::Split,
            ViewMode::Split => ViewMode::Rendered,
            ViewMode::Rendered => ViewMode::Raw,
        }
    }

    /// Get a display label for the mode.
    pub fn label(&self) -> &'static str {
        match self {
            ViewMode::Raw => "Raw",
            ViewMode::Rendered => "Rendered",
            ViewMode::Split => "Split",
        }
    }

    /// Get an icon/symbol for the mode.
    #[allow(dead_code)]
    pub fn icon(&self) -> &'static str {
        use crate::ui::phosphor_icons::{COLUMNS, EYE, NOTE_PENCIL};
        match self {
            ViewMode::Raw => NOTE_PENCIL,
            ViewMode::Rendered => EYE,
            ViewMode::Split => COLUMNS,
        }
    }

    /// Check if this mode shows the raw editor.
    pub fn shows_raw(&self) -> bool {
        matches!(self, ViewMode::Raw | ViewMode::Split)
    }

    /// Check if this mode shows the rendered preview.
    pub fn shows_rendered(&self) -> bool {
        matches!(self, ViewMode::Rendered | ViewMode::Split)
    }

    /// Get all available view modes.
    pub fn all() -> &'static [ViewMode] {
        &[ViewMode::Raw, ViewMode::Rendered, ViewMode::Split]
    }

    /// Get a description of the view mode.
    pub fn description(&self) -> &'static str {
        match self {
            ViewMode::Raw => "Plain markdown text editing",
            ViewMode::Rendered => "WYSIWYG rendered editing",
            ViewMode::Split => "Raw editor + rendered preview side by side",
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Minimap Mode Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Minimap display mode for the editor.
///
/// Controls which type of minimap is displayed:
/// - `Auto`: Semantic for markdown files, pixel for others (default)
/// - `Semantic`: Always show semantic minimap (heading/structure overview)
/// - `Pixel`: Always show pixel minimap (code overview)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MinimapMode {
    /// Automatic: semantic for markdown, pixel for code files (default)
    #[default]
    Auto,
    /// Always use semantic minimap (structure-based with headings)
    Semantic,
    /// Always use pixel minimap (code overview)
    Pixel,
}

impl MinimapMode {
    /// Get the display name for the minimap mode.
    pub fn display_name(&self) -> &'static str {
        match self {
            MinimapMode::Auto => "Auto",
            MinimapMode::Semantic => "Semantic",
            MinimapMode::Pixel => "Pixel",
        }
    }

    /// Get a description of the minimap mode.
    pub fn description(&self) -> &'static str {
        match self {
            MinimapMode::Auto => "Semantic for markdown, pixel for code",
            MinimapMode::Semantic => "Structure-based with headings and sections",
            MinimapMode::Pixel => "Code overview with character rendering",
        }
    }

    /// Get all available minimap modes.
    pub fn all() -> &'static [MinimapMode] {
        &[MinimapMode::Auto, MinimapMode::Semantic, MinimapMode::Pixel]
    }

    /// Determine if semantic minimap should be used based on mode and file type.
    ///
    /// # Arguments
    /// * `is_markdown` - Whether the current file is a markdown file
    ///
    /// # Returns
    /// `true` if semantic minimap should be used, `false` for pixel minimap
    pub fn use_semantic(&self, is_markdown: bool) -> bool {
        match self {
            MinimapMode::Auto => is_markdown,
            MinimapMode::Semantic => true,
            MinimapMode::Pixel => false,
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Outline Panel Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Which side of the editor the outline panel should appear on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutlinePanelSide {
    /// Outline panel on the left side
    Left,
    /// Outline panel on the right side (default)
    #[default]
    Right,
}

impl OutlinePanelSide {
    /// Toggle between left and right.
    #[allow(dead_code)]
    pub fn toggle(&self) -> Self {
        match self {
            OutlinePanelSide::Left => OutlinePanelSide::Right,
            OutlinePanelSide::Right => OutlinePanelSide::Left,
        }
    }

    /// Get display label.
    #[allow(dead_code)]
    pub fn label(&self) -> &'static str {
        match self {
            OutlinePanelSide::Left => "Left",
            OutlinePanelSide::Right => "Right",
        }
    }
}
