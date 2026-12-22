//! `FontDefinitions` construction, priority ordering, pre-warming, and text shaping lookup.

use egui::{FontData, FontDefinitions, FontFamily, FontId, TextStyle};
use log::{info, warn};
use std::collections::BTreeMap;
use std::sync::Arc;

use super::cache::{
    are_cjk_fonts_loaded, are_complex_script_fonts_loaded, bump_font_generation,
    current_rendered_custom_font_name, current_terminal_font_name, get_complex_script_font_data,
    get_custom_font_bytes, get_loaded_cjk_fonts, get_rendered_custom_font_bytes,
    get_terminal_font_bytes, has_rendered_custom_font_bytes, has_terminal_font_bytes,
    inter_bold_arc, inter_bold_italic_arc, inter_italic_arc, inter_regular_arc, jetbrains_bold_arc,
    jetbrains_bold_italic_arc, jetbrains_italic_arc, jetbrains_regular_arc, schedule_prewarm,
    set_custom_font_bytes, set_last_custom_font_error, set_rendered_custom_font_bytes,
    set_rendered_custom_font_name, set_terminal_font_bytes, source_han_sans_sc_arc,
    source_han_sans_sc_bold_arc, take_last_custom_font_error, take_needs_prewarm,
};
use super::scripts::{
    add_cjk_fallbacks, add_complex_script_fallbacks, detect_cjk_scripts, detect_complex_scripts,
    first_strong_complex_script_font_key, load_cjk_fonts_selective,
    load_complex_script_fonts_selective, CjkFontState, CjkLoadSpec, ComplexScriptFontPreferences,
    ComplexScriptLoadSpec,
};
use super::system::{
    detect_system_cjk_locale, load_system_font, load_system_font_by_name, nerd_font_candidates,
    non_empty_custom_font_name,
};
use super::{
    FONT_CJK_SC, FONT_CJK_SC_BOLD, FONT_CUSTOM, FONT_CUSTOM_RENDERED, FONT_INTER, FONT_INTER_BOLD,
    FONT_INTER_BOLD_ITALIC, FONT_INTER_ITALIC, FONT_JETBRAINS, FONT_JETBRAINS_BOLD,
    FONT_JETBRAINS_BOLD_ITALIC, FONT_JETBRAINS_ITALIC, FONT_NERD_FALLBACK, FONT_PHOSPHOR,
    FONT_TERMINAL_CUSTOM, INTER_BOLD, INTER_BOLD_ITALIC, INTER_ITALIC, INTER_REGULAR,
    JETBRAINS_BOLD, JETBRAINS_BOLD_ITALIC, JETBRAINS_ITALIC, JETBRAINS_REGULAR,
    SOURCE_HAN_SANS_SC_BOLD,
};
use crate::config::{CjkFontPreference, EditorFont};

// ─────────────────────────────────────────────────────────────────────────────
// CJK Font Preloading
// ─────────────────────────────────────────────────────────────────────────────

fn single_cjk_spec(preference: CjkFontPreference) -> Option<CjkLoadSpec> {
    match preference {
        CjkFontPreference::Japanese => Some(CjkLoadSpec {
            load_japanese: true,
            ..Default::default()
        }),
        CjkFontPreference::Korean => Some(CjkLoadSpec {
            load_korean: true,
            ..Default::default()
        }),
        CjkFontPreference::SimplifiedChinese => Some(CjkLoadSpec {
            load_chinese_sc: true,
            ..Default::default()
        }),
        CjkFontPreference::TraditionalChinese => Some(CjkLoadSpec {
            load_chinese_tc: true,
            ..Default::default()
        }),
        CjkFontPreference::Auto => None,
    }
}

/// Preload the CJK font for the system locale if detected.
///
/// This should be called early in app initialization to preload the user's
/// likely-needed CJK font based on their system language setting.
/// Only preloads if `cjk_preference` is Auto (user hasn't explicitly chosen).
///
/// Returns `true` if a font was preloaded, `false` otherwise.
pub fn preload_system_locale_cjk_font(
    ctx: &egui::Context,
    cjk_preference: CjkFontPreference,
) -> bool {
    // Only preload based on system locale if user preference is Auto
    if cjk_preference != CjkFontPreference::Auto {
        info!(
            "User has explicit CJK preference {:?} - skipping system locale preload",
            cjk_preference
        );
        return false;
    }

    if let Some(detected) = detect_system_cjk_locale() {
        let Some(spec) = single_cjk_spec(detected) else {
            return false;
        };

        info!("Preloading CJK font for system locale: {:?}", detected);
        let fonts = create_font_definitions_with_cjk_spec(None, None, detected, &spec, None);
        ctx.set_fonts(fonts);
        bump_font_generation();
        configure_text_styles(ctx);
        schedule_prewarm();

        return true;
    }

    false
}

/// Preload the CJK font for an explicit user preference.
///
/// When the user has explicitly chosen a CJK font preference (non-Auto),
/// preload that single font at startup so restored tabs render correctly
/// without waiting for lazy detection.
///
/// Returns `true` if a font was preloaded, `false` otherwise.
pub fn preload_explicit_cjk_font(ctx: &egui::Context, cjk_preference: CjkFontPreference) -> bool {
    preload_explicit_cjk_font_with_custom(ctx, cjk_preference, None, None)
}

/// Preload the CJK font for an explicit preference, preserving custom font.
///
/// Same as `preload_explicit_cjk_font` but also accepts a custom font name
/// so that an existing custom font selection is not lost during font rebuild.
pub fn preload_explicit_cjk_font_with_custom(
    ctx: &egui::Context,
    cjk_preference: CjkFontPreference,
    custom_font: Option<&str>,
    rendered_custom_font: Option<&str>,
) -> bool {
    // Only preload for explicit preferences (not Auto)
    let Some(spec) = single_cjk_spec(cjk_preference) else {
        return false;
    };

    set_rendered_custom_font_name(rendered_custom_font);
    info!(
        "Preloading CJK font for explicit preference: {:?}",
        cjk_preference
    );
    let fonts = create_font_definitions_with_cjk_spec(
        custom_font,
        rendered_custom_font,
        cjk_preference,
        &spec,
        None,
    );
    ctx.set_fonts(fonts);
    bump_font_generation();
    configure_text_styles(ctx);
    schedule_prewarm();

    true
}

// ─────────────────────────────────────────────────────────────────────────────
// HarfRust shaping: FontData / TTF bytes aligned with egui font families
// ─────────────────────────────────────────────────────────────────────────────

/// Embedded TTF bytes for the primary face used with [`FontFamily::Proportional`] (Inter Regular).
#[must_use]
pub fn ttf_bytes_proportional_regular() -> &'static [u8] {
    INTER_REGULAR
}

/// Embedded TTF bytes for the primary face used with [`FontFamily::Monospace`] (JetBrains Mono Regular).
#[must_use]
pub fn ttf_bytes_monospace_regular() -> &'static [u8] {
    JETBRAINS_REGULAR
}

/// Vertical line height in **points** for `font_id`, from egui's loaded font metrics.
///
/// Prefer this over laying out an empty string: with egui 0.34's skrifa backend an
/// empty galley can report zero height while [`Fonts::row_height`] stays correct.
#[must_use]
pub fn row_height_for_font(ctx: &egui::Context, font_id: &FontId) -> f32 {
    ctx.fonts_mut(|fonts| fonts.row_height(font_id))
}

/// Map an egui [`FontId`] to embedded font bytes for [`harfrust`](crate::editor::mdoxide::shaping).
///
/// Kept for callers requiring `&'static [u8]`. Prefer [`font_data_for_font_id_shaping`]
/// or [`font_data_for_text_shaping`] so custom and complex-script fonts resolve to
/// their actual loaded `Arc<FontData>` without leaking memory.
#[must_use]
pub fn ttf_bytes_for_font_id_shaping(font_id: &FontId) -> &'static [u8] {
    match &font_id.family {
        FontFamily::Proportional => INTER_REGULAR,
        FontFamily::Monospace => JETBRAINS_REGULAR,
        FontFamily::Name(name) => match name.as_ref() {
            FONT_INTER => INTER_REGULAR,
            FONT_INTER_BOLD => INTER_BOLD,
            FONT_INTER_ITALIC => INTER_ITALIC,
            FONT_INTER_BOLD_ITALIC => INTER_BOLD_ITALIC,
            FONT_JETBRAINS => JETBRAINS_REGULAR,
            FONT_JETBRAINS_BOLD => JETBRAINS_BOLD,
            FONT_JETBRAINS_ITALIC => JETBRAINS_ITALIC,
            FONT_JETBRAINS_BOLD_ITALIC => JETBRAINS_BOLD_ITALIC,
            FONT_CJK_SC_BOLD => SOURCE_HAN_SANS_SC_BOLD,
            FONT_TERMINAL_CUSTOM => JETBRAINS_REGULAR,
            _ => INTER_REGULAR,
        },
    }
}

/// Return the loaded [`Arc<FontData>`] for a [`FontId`], avoiding `Box::leak`.
#[must_use]
pub(crate) fn font_data_for_font_id_shaping(font_id: &FontId) -> Arc<FontData> {
    match &font_id.family {
        FontFamily::Proportional => inter_regular_arc(),
        FontFamily::Monospace => jetbrains_regular_arc(),
        FontFamily::Name(name) => match name.as_ref() {
            FONT_INTER => inter_regular_arc(),
            FONT_INTER_BOLD => inter_bold_arc(),
            FONT_INTER_ITALIC => inter_italic_arc(),
            FONT_INTER_BOLD_ITALIC => inter_bold_italic_arc(),
            FONT_JETBRAINS => jetbrains_regular_arc(),
            FONT_JETBRAINS_BOLD => jetbrains_bold_arc(),
            FONT_JETBRAINS_ITALIC => jetbrains_italic_arc(),
            FONT_JETBRAINS_BOLD_ITALIC => jetbrains_bold_italic_arc(),
            FONT_CJK_SC => source_han_sans_sc_arc(),
            FONT_CJK_SC_BOLD => source_han_sans_sc_bold_arc(),
            FONT_CUSTOM => get_custom_font_bytes().unwrap_or_else(inter_regular_arc),
            FONT_CUSTOM_RENDERED => {
                get_rendered_custom_font_bytes().unwrap_or_else(inter_regular_arc)
            }
            FONT_TERMINAL_CUSTOM => get_terminal_font_bytes().unwrap_or_else(jetbrains_regular_arc),
            other => get_complex_script_font_data(other).unwrap_or_else(inter_regular_arc),
        },
    }
}

/// Select the actual loaded [`Arc<FontData>`] for shaping `text` with `font_id`.
///
/// When the first strong script of `text` is a complex script whose font has been
/// loaded, that complex-script font is returned instead of falling back to Latin.
#[must_use]
pub(crate) fn font_data_for_text_shaping(text: &str, font_id: &FontId) -> Arc<FontData> {
    if let Some(script_key) = first_strong_complex_script_font_key(text) {
        if let Some(data) = get_complex_script_font_data(script_key) {
            return data;
        }
    }
    font_data_for_font_id_shaping(font_id)
}

// ─────────────────────────────────────────────────────────────────────────────
// FontDefinitions Construction
// ─────────────────────────────────────────────────────────────────────────────

/// Create font definitions with custom fonts loaded.
///
/// This sets up:
/// - Inter as the proportional (UI) font with bold/italic variants
/// - JetBrains Mono as the monospace (code) font with bold/italic variants
/// - Custom named font families for explicit bold/italic access
/// - Optional custom system font
/// - CJK fonts in order based on user preference
pub fn create_font_definitions() -> FontDefinitions {
    create_font_definitions_with_settings(None, None, CjkFontPreference::Auto, true, None)
}

/// Create font definitions without loading CJK fonts.
///
/// Use this for faster startup when CJK support is not immediately needed.
/// Call `load_cjk_for_text()` later when CJK text is detected.
pub fn create_font_definitions_lazy() -> FontDefinitions {
    create_font_definitions_with_settings(None, None, CjkFontPreference::Auto, false, None)
}

/// Load the rendered-view custom font into its own key (falling back to Inter on failure).
fn load_rendered_custom_font(fonts: &mut FontDefinitions, font_name: &str) -> bool {
    match load_system_font_by_name(font_name) {
        Ok(data) => {
            set_rendered_custom_font_bytes(Some(data.clone()));
            fonts
                .font_data
                .insert(FONT_CUSTOM_RENDERED.to_owned(), data);
            info!("Loaded rendered-view custom font: {}", font_name);
            true
        }
        Err(reason) => {
            warn!("Rendered-view custom font failed: {}", reason);
            set_rendered_custom_font_bytes(None);
            false
        }
    }
}

/// Register the rendered custom family with Inter/JetBrains/CJK fallbacks.
fn register_rendered_custom_family(
    fonts: &mut FontDefinitions,
    loaded: bool,
    load_cjk: bool,
    cjk_state: &CjkFontState,
    cjk_preference: CjkFontPreference,
) {
    if !loaded {
        return;
    }
    let family = FontFamily::Name(FONT_CUSTOM_RENDERED.into());
    fonts.families.insert(
        family.clone(),
        vec![
            FONT_CUSTOM_RENDERED.to_owned(),
            FONT_INTER.to_owned(),
            FONT_JETBRAINS.to_owned(),
        ],
    );
    if load_cjk {
        add_cjk_fallbacks(fonts, family, cjk_state, cjk_preference);
    }
}

/// Add the first installed Nerd Font as the terminal glyph fallback.
fn register_nerd_font_fallback(fonts: &mut FontDefinitions) {
    if fonts.font_data.contains_key(FONT_NERD_FALLBACK) {
        return;
    }
    let Some(data) = load_system_font(nerd_font_candidates()) else {
        return;
    };
    fonts.font_data.insert(FONT_NERD_FALLBACK.to_owned(), data);

    let monospace = FontFamily::Monospace;
    fonts
        .families
        .entry(monospace)
        .or_default()
        .push(FONT_NERD_FALLBACK.to_owned());

    let terminal_family = FontFamily::Name(FONT_TERMINAL_CUSTOM.into());
    if fonts.families.contains_key(&terminal_family) {
        fonts
            .families
            .entry(terminal_family)
            .or_default()
            .push(FONT_NERD_FALLBACK.to_owned());
    }
    info!("Registered Nerd Font glyph fallback for terminal");
}

/// Load the terminal custom font into its own key (falling back to JetBrains).
fn load_terminal_custom_font(fonts: &mut FontDefinitions, font_name: &str) -> bool {
    match load_system_font_by_name(font_name) {
        Ok(data) => {
            set_terminal_font_bytes(Some(data.clone()));
            fonts
                .font_data
                .insert(FONT_TERMINAL_CUSTOM.to_owned(), data);
            info!("Loaded terminal custom font: {}", font_name);
            true
        }
        Err(reason) => {
            warn!("Terminal custom font failed: {}", reason);
            set_terminal_font_bytes(None);
            false
        }
    }
}

fn register_terminal_custom_family(
    fonts: &mut FontDefinitions,
    loaded: bool,
    load_cjk: bool,
    cjk_state: &CjkFontState,
    cjk_preference: CjkFontPreference,
) {
    if !loaded {
        return;
    }
    let family = FontFamily::Name(FONT_TERMINAL_CUSTOM.into());
    fonts.families.insert(
        family.clone(),
        vec![
            FONT_TERMINAL_CUSTOM.to_owned(),
            FONT_JETBRAINS.to_owned(),
            FONT_INTER.to_owned(),
        ],
    );
    if load_cjk {
        add_cjk_fallbacks(fonts, family, cjk_state, cjk_preference);
    }
}

fn create_font_definitions_internal(
    custom_font: Option<&str>,
    rendered_custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    cjk_spec: Option<&CjkLoadSpec>,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) -> FontDefinitions {
    let custom_font = non_empty_custom_font_name(custom_font);
    let rendered_custom_font = non_empty_custom_font_name(rendered_custom_font);
    let mut fonts = FontDefinitions::default();

    // Clear egui's built-in default family lists (e.g., Ubuntu-Light / Hack) so
    // Custom -> Inter -> JetBrainsMono always take precedence without fallback interference.
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .clear();
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .clear();

    // Insert Inter font variants (always available as UI fallback)
    fonts
        .font_data
        .insert(FONT_INTER.to_owned(), inter_regular_arc());
    fonts
        .font_data
        .insert(FONT_INTER_BOLD.to_owned(), inter_bold_arc());
    fonts
        .font_data
        .insert(FONT_INTER_ITALIC.to_owned(), inter_italic_arc());
    fonts
        .font_data
        .insert(FONT_INTER_BOLD_ITALIC.to_owned(), inter_bold_italic_arc());

    // Insert JetBrains Mono font variants
    fonts
        .font_data
        .insert(FONT_JETBRAINS.to_owned(), jetbrains_regular_arc());
    fonts
        .font_data
        .insert(FONT_JETBRAINS_BOLD.to_owned(), jetbrains_bold_arc());
    fonts
        .font_data
        .insert(FONT_JETBRAINS_ITALIC.to_owned(), jetbrains_italic_arc());
    fonts.font_data.insert(
        FONT_JETBRAINS_BOLD_ITALIC.to_owned(),
        jetbrains_bold_italic_arc(),
    );

    // Load custom font if specified
    let custom_loaded = if let Some(font_name) = custom_font {
        match load_system_font_by_name(font_name) {
            Ok(data) => {
                set_custom_font_bytes(Some(data.clone()));
                set_last_custom_font_error(None);
                fonts.font_data.insert(FONT_CUSTOM.to_owned(), data);
                info!("Loaded custom font: {}", font_name);
                true
            }
            Err(reason) => {
                warn!("Custom font failed: {}", reason);
                set_custom_font_bytes(None);
                set_last_custom_font_error(Some(reason));
                false
            }
        }
    } else {
        set_custom_font_bytes(None);
        set_last_custom_font_error(None);
        false
    };

    let rendered_custom_loaded = rendered_custom_font
        .map(|name| load_rendered_custom_font(&mut fonts, name))
        .unwrap_or(false);
    if rendered_custom_font.is_none() {
        set_rendered_custom_font_bytes(None);
    }

    let terminal_font_name = current_terminal_font_name();
    let terminal_font_loaded = terminal_font_name
        .as_deref()
        .map(|name| load_terminal_custom_font(&mut fonts, name))
        .unwrap_or(false);
    if terminal_font_name.is_none() {
        set_terminal_font_bytes(None);
    }

    // Load CJK fonts according to spec (if provided; None skips CJK in lazy mode)
    let load_cjk = cjk_spec.is_some();
    let cjk_state = if let Some(spec) = cjk_spec {
        load_cjk_fonts_selective(&mut fonts, spec)
    } else {
        info!("Skipping CJK font loading (lazy mode)");
        CjkFontState::default()
    };

    // Load complex script fonts from atomic flags (preserves already-loaded fonts across rebuilds)
    let cs_spec = ComplexScriptLoadSpec::from_loaded_flags();
    let cs_state =
        load_complex_script_fonts_selective(&mut fonts, &cs_spec, complex_script_preferences);

    // Set up Proportional font family
    // Order: Custom (if set) -> Inter -> JetBrains Mono (for box-drawing/symbols) -> CJK -> complex scripts -> emoji
    if custom_loaded {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push(FONT_CUSTOM.to_owned());
    }
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .push(FONT_INTER.to_owned());
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .push(FONT_JETBRAINS.to_owned());

    if cjk_state.any_loaded() {
        add_cjk_fallbacks(
            &mut fonts,
            FontFamily::Proportional,
            &cjk_state,
            cjk_preference,
        );
    }
    if cs_state.any_loaded() {
        add_complex_script_fallbacks(&mut fonts, FontFamily::Proportional, &cs_state);
    }

    // Set up Monospace font family
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push(FONT_JETBRAINS.to_owned());

    if cjk_state.any_loaded() {
        add_cjk_fallbacks(
            &mut fonts,
            FontFamily::Monospace,
            &cjk_state,
            cjk_preference,
        );
    }
    if cs_state.any_loaded() {
        add_complex_script_fallbacks(&mut fonts, FontFamily::Monospace, &cs_state);
    }

    // Emoji fallback: system emoji fonts cover glyphs Inter/JetBrains lack.
    // Appended AFTER Custom -> Inter -> JetBrainsMono so emoji never shadows primary glyphs.
    if let Some(data) = load_system_font(&[
        "Noto Color Emoji",
        "Segoe UI Emoji",
        "Apple Color Emoji",
        "Noto Emoji",
    ]) {
        fonts.font_data.insert("emoji-fallback".to_owned(), data);
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("emoji-fallback".to_owned());
        }
        info!("Loaded system emoji fallback font");
    }

    // Get fallback fonts from default families
    let proportional_fallbacks: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let monospace_fallbacks: Vec<String> = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    // Create custom named font families for explicit style access
    if custom_loaded {
        let mut custom_family = vec![FONT_CUSTOM.to_owned()];
        custom_family.extend(proportional_fallbacks.clone());
        fonts
            .families
            .insert(FontFamily::Name(FONT_CUSTOM.into()), custom_family);
    }

    // Inter variants with JetBrains Mono as fallback for missing glyphs (box-drawing, etc.)
    let mut inter_family = vec![FONT_INTER.to_owned(), FONT_JETBRAINS.to_owned()];
    inter_family.extend(proportional_fallbacks.clone());
    fonts
        .families
        .insert(FontFamily::Name(FONT_INTER.into()), inter_family);

    let mut inter_bold_family = vec![FONT_INTER_BOLD.to_owned(), FONT_JETBRAINS_BOLD.to_owned()];
    if cjk_state.sc_loaded {
        inter_bold_family.push(FONT_CJK_SC_BOLD.to_owned());
    }
    inter_bold_family.extend(proportional_fallbacks.clone());
    fonts
        .families
        .insert(FontFamily::Name(FONT_INTER_BOLD.into()), inter_bold_family);

    let mut inter_italic_family = vec![
        FONT_INTER_ITALIC.to_owned(),
        FONT_JETBRAINS_ITALIC.to_owned(),
    ];
    inter_italic_family.extend(proportional_fallbacks.clone());
    fonts.families.insert(
        FontFamily::Name(FONT_INTER_ITALIC.into()),
        inter_italic_family,
    );

    let mut inter_bold_italic_family = vec![
        FONT_INTER_BOLD_ITALIC.to_owned(),
        FONT_JETBRAINS_BOLD_ITALIC.to_owned(),
    ];
    if cjk_state.sc_loaded {
        inter_bold_italic_family.push(FONT_CJK_SC_BOLD.to_owned());
    }
    inter_bold_italic_family.extend(proportional_fallbacks);
    fonts.families.insert(
        FontFamily::Name(FONT_INTER_BOLD_ITALIC.into()),
        inter_bold_italic_family,
    );

    // JetBrains Mono variants with monospace fallbacks
    let mut jetbrains_family = vec![FONT_JETBRAINS.to_owned()];
    jetbrains_family.extend(monospace_fallbacks.clone());
    fonts
        .families
        .insert(FontFamily::Name(FONT_JETBRAINS.into()), jetbrains_family);

    let mut jetbrains_bold_family = vec![FONT_JETBRAINS_BOLD.to_owned()];
    if cjk_state.sc_loaded {
        jetbrains_bold_family.push(FONT_CJK_SC_BOLD.to_owned());
    }
    jetbrains_bold_family.extend(monospace_fallbacks.clone());
    fonts.families.insert(
        FontFamily::Name(FONT_JETBRAINS_BOLD.into()),
        jetbrains_bold_family,
    );

    let mut jetbrains_italic_family = vec![FONT_JETBRAINS_ITALIC.to_owned()];
    jetbrains_italic_family.extend(monospace_fallbacks.clone());
    fonts.families.insert(
        FontFamily::Name(FONT_JETBRAINS_ITALIC.into()),
        jetbrains_italic_family,
    );

    let mut jetbrains_bold_italic_family = vec![FONT_JETBRAINS_BOLD_ITALIC.to_owned()];
    if cjk_state.sc_loaded {
        jetbrains_bold_italic_family.push(FONT_CJK_SC_BOLD.to_owned());
    }
    jetbrains_bold_italic_family.extend(monospace_fallbacks);
    fonts.families.insert(
        FontFamily::Name(FONT_JETBRAINS_BOLD_ITALIC.into()),
        jetbrains_bold_italic_family,
    );

    register_rendered_custom_family(
        &mut fonts,
        rendered_custom_loaded,
        load_cjk,
        &cjk_state,
        cjk_preference,
    );
    register_terminal_custom_family(
        &mut fonts,
        terminal_font_loaded,
        load_cjk,
        &cjk_state,
        cjk_preference,
    );
    register_nerd_font_fallback(&mut fonts);

    info!(
        "Loaded fonts: CJK(KR={}, JP={}, SC={}, TC={}), ComplexScript={}, custom={}",
        cjk_state.kr_loaded,
        cjk_state.jp_loaded,
        cjk_state.sc_loaded,
        cjk_state.tc_loaded,
        cs_state.any_loaded(),
        custom_font.unwrap_or("none")
    );

    register_phosphor_icon_font(&mut fonts);
    fonts
}

/// Create font definitions with selective CJK font loading.
///
/// This function loads only the specific CJK fonts specified in the `CjkLoadSpec`,
/// enabling memory-efficient font loading based on detected scripts.
pub fn create_font_definitions_with_cjk_spec(
    custom_font: Option<&str>,
    rendered_custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    spec: &CjkLoadSpec,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) -> FontDefinitions {
    create_font_definitions_internal(
        custom_font,
        rendered_custom_font,
        cjk_preference,
        Some(spec),
        complex_script_preferences,
    )
}

/// Create font definitions with custom settings.
///
/// # Arguments
///
/// * `custom_font` - Optional custom system font name to use as primary editor font
/// * `cjk_preference` - CJK font preference for regional glyph variants
/// * `load_cjk` - Whether to load CJK fonts immediately (false for lazy loading)
/// * `complex_script_preferences` - Optional per-script font preferences
pub fn create_font_definitions_with_settings(
    custom_font: Option<&str>,
    rendered_custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    load_cjk: bool,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) -> FontDefinitions {
    let all_spec = CjkLoadSpec::all();
    create_font_definitions_internal(
        custom_font,
        rendered_custom_font,
        cjk_preference,
        if load_cjk { Some(&all_spec) } else { None },
        complex_script_preferences,
    )
}

/// Register the Phosphor icon font for ribbon/toolbar glyphs.
fn register_phosphor_icon_font(fonts: &mut FontDefinitions) {
    egui_phosphor::add_to_fonts(fonts, egui_phosphor::Variant::Regular);
    fonts
        .families
        .entry(FontFamily::Name(FONT_PHOSPHOR.into()))
        .or_default()
        .push(FONT_PHOSPHOR.to_owned());
}

// ─────────────────────────────────────────────────────────────────────────────
// Font Atlas Pre-warming
// ─────────────────────────────────────────────────────────────────────────────

/// Common box-drawing characters used in ASCII diagrams.
/// These are in the Unicode Box Drawing block (U+2500–U+257F).
const BOX_DRAWING_CHARS: &str = "─│┌┐└┘├┤┬┴┼━┃┏┓┗┛┣┫┳┻╋╔╗╚╝╠╣╦╩╬═║▀▄█▌▐░▒▓";

/// Common symbols that might not be in the initial font atlas.
/// Includes arrows, bullets, checkmarks, mathematical brackets, and common UI symbols.
/// Note: ⟨⟩ (U+27E8/U+27E9) are mathematical angle brackets used for HTML indicators in preview.
/// Note: ↻↺ (U+21BB/U+21BA) are clockwise/counter-clockwise arrows for refresh actions.
const COMMON_SYMBOLS: &str = "←→↑↓↔↕⇐⇒⇑⇓⇄⇅↳↵⤵•◦●○■□▪▫◆◇★☆✓✗✘✔✕✖…⋯⟨⟩«»⚠◐↻↺";

/// Pre-warm the font atlas with commonly used special characters.
///
/// egui's font atlas is built lazily, only rasterizing glyphs when first needed.
/// This can cause box-drawing characters (used in ASCII diagrams) to appear as
/// squares on the first render. By pre-warming the atlas with these characters,
/// we ensure they're available from the start.
///
/// This function queries glyph widths for the characters, which forces egui to
/// rasterize them into the font texture atlas.
fn prewarm_font_atlas(ctx: &egui::Context) {
    // Use a reasonable font size that matches typical editor usage
    let font_id = FontId::new(14.0, FontFamily::Proportional);

    // Pre-warm by querying glyph widths - this forces rasterization
    ctx.fonts_mut(|fonts| {
        for c in BOX_DRAWING_CHARS.chars() {
            let _ = fonts.glyph_width(&font_id, c);
        }
        for c in COMMON_SYMBOLS.chars() {
            let _ = fonts.glyph_width(&font_id, c);
        }
    });

    // Also pre-warm monospace font for code blocks
    let mono_font_id = FontId::new(14.0, FontFamily::Monospace);
    ctx.fonts_mut(|fonts| {
        for c in BOX_DRAWING_CHARS.chars() {
            let _ = fonts.glyph_width(&mono_font_id, c);
        }
    });

    // Bump font generation again after pre-warming to invalidate any galleys
    // that might have been created with incomplete atlas during the first frame
    bump_font_generation();

    info!(
        "Pre-warmed font atlas with {} box-drawing and {} symbol characters",
        BOX_DRAWING_CHARS.chars().count(),
        COMMON_SYMBOLS.chars().count()
    );
}

/// Check if pre-warming is needed and perform it if so.
///
/// This should be called during update() after the context is fully initialized.
/// It pre-warms the font atlas with box-drawing and common symbol characters,
/// then bumps the font generation to invalidate any galleys created before
/// the atlas was fully populated.
pub fn check_and_prewarm_if_needed(ctx: &egui::Context) {
    if take_needs_prewarm() {
        prewarm_font_atlas(ctx);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Context Setup & Runtime Reloading
// ─────────────────────────────────────────────────────────────────────────────

/// Apply custom fonts to an egui context.
///
/// This should be called once during application initialization.
/// Loads all fonts including CJK immediately.
pub fn setup_fonts(ctx: &egui::Context) {
    setup_fonts_with_settings(ctx, None, CjkFontPreference::Auto, None);
}

/// Apply custom fonts to an egui context with lazy CJK loading.
///
/// This version skips CJK font loading at startup for faster initialization.
/// Call `ensure_cjk_fonts_loaded()` when CJK text is detected.
pub fn setup_fonts_lazy(ctx: &egui::Context) {
    let fonts = create_font_definitions_lazy();
    ctx.set_fonts(fonts);
    bump_font_generation();
    configure_text_styles(ctx);
    // Schedule font atlas pre-warming for the first frame
    // (can't call ctx.fonts() until after Context::run())
    schedule_prewarm();
    info!("Configured fonts in lazy mode (CJK deferred)");
}

/// Apply custom fonts to an egui context with settings.
///
/// # Arguments
///
/// * `ctx` - The egui context
/// * `custom_font` - Optional custom system font name
/// * `cjk_preference` - CJK font preference for regional glyph variants
/// * `complex_script_preferences` - Optional per-script font preferences
pub fn setup_fonts_with_settings(
    ctx: &egui::Context,
    custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) {
    let rendered_custom = current_rendered_custom_font_name();
    let fonts = create_font_definitions_with_settings(
        custom_font,
        rendered_custom.as_deref(),
        cjk_preference,
        true,
        complex_script_preferences,
    );

    // Defensive fallback: if a non-Auto CJK preference resulted in *no CJK fonts
    // being added to this FontDefinitions*, retry with Auto.
    let has_any_cjk_font = fonts.font_data.contains_key("CJK_KR")
        || fonts.font_data.contains_key("CJK_JP")
        || fonts.font_data.contains_key("CJK_SC")
        || fonts.font_data.contains_key("CJK_TC");

    let final_fonts = if cjk_preference != CjkFontPreference::Auto && !has_any_cjk_font {
        warn!(
            "CJK preference {:?} produced no CJK fonts; falling back to Auto",
            cjk_preference
        );
        create_font_definitions_with_settings(
            custom_font,
            rendered_custom.as_deref(),
            CjkFontPreference::Auto,
            true,
            complex_script_preferences,
        )
    } else {
        fonts
    };

    ctx.set_fonts(final_fonts);

    bump_font_generation();
    configure_text_styles(ctx);
    schedule_prewarm();

    info!(
        "Configured egui text styles with custom_font={:?}, cjk_preference={:?}",
        custom_font, cjk_preference
    );
}

/// Configure text styles for the egui context.
fn configure_text_styles(ctx: &egui::Context) {
    let text_styles: BTreeMap<TextStyle, FontId> = [
        (
            TextStyle::Heading,
            FontId::new(25.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
        (
            TextStyle::Monospace,
            FontId::new(15.0, FontFamily::Monospace),
        ),
        (
            TextStyle::Button,
            FontId::new(15.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(13.0, FontFamily::Proportional),
        ),
    ]
    .into();

    ctx.global_style_mut(|style| {
        style.text_styles = text_styles.clone();
    });
}

/// Reload fonts at runtime with new settings.
///
/// This can be called when font settings change in the UI.
/// IMPORTANT: This only reloads CJK fonts that are ALREADY loaded to avoid
/// loading all 4 CJK fonts (~80MB) just because the preference changed.
/// New CJK fonts are loaded lazily when text containing those scripts is detected.
///
/// Returns `Some(error_message)` if the custom font failed to load (the font
/// system still falls back to Inter so the app keeps working).
pub fn reload_fonts(
    ctx: &egui::Context,
    custom_font: Option<&str>,
    rendered_custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) -> Option<String> {
    set_rendered_custom_font_name(rendered_custom_font);
    info!(
        "Reloading fonts with custom_font={:?}, rendered_custom_font={:?}, cjk_preference={:?}",
        custom_font, rendered_custom_font, cjk_preference
    );

    // Build a CjkLoadSpec from what's ALREADY loaded - don't load new ones
    // This preserves memory by not eagerly loading all CJK fonts
    let spec = CjkLoadSpec::from_loaded_flags();

    info!(
        "Reloading with already-loaded CJK fonts: KR={}, JP={}, SC={}, TC={}",
        spec.load_korean, spec.load_japanese, spec.load_chinese_sc, spec.load_chinese_tc
    );

    let rendered_custom = current_rendered_custom_font_name();
    let fonts = create_font_definitions_with_cjk_spec(
        custom_font,
        rendered_custom.as_deref(),
        cjk_preference,
        &spec,
        complex_script_preferences,
    );

    ctx.set_fonts(fonts);

    bump_font_generation();
    configure_text_styles(ctx);
    // Font atlas cannot be accessed until after the first Context::run()
    schedule_prewarm();

    // Retrieve any error that occurred during custom font loading
    take_last_custom_font_error()
}

/// Ensure CJK fonts are loaded on-demand (loads ALL CJK fonts).
///
/// This function loads all CJK fonts regardless of what scripts are detected.
/// For more memory-efficient loading, use `load_cjk_for_text()` instead.
///
/// # Arguments
///
/// * `ctx` - The egui context
/// * `custom_font` - Optional custom system font name
/// * `cjk_preference` - CJK font preference for regional glyph variants
///
/// # Returns
///
/// `true` if any new CJK fonts were loaded, `false` if all were already loaded.
pub fn ensure_cjk_fonts_loaded(
    ctx: &egui::Context,
    custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) -> bool {
    // Load all CJK fonts
    info!("Loading all CJK fonts");
    let rendered_custom = current_rendered_custom_font_name();
    let fonts = create_font_definitions_with_settings(
        custom_font,
        rendered_custom.as_deref(),
        cjk_preference,
        true,
        complex_script_preferences,
    );
    ctx.set_fonts(fonts);
    bump_font_generation();
    configure_text_styles(ctx);
    schedule_prewarm();
    true
}

/// Load only the CJK fonts needed for specific text content.
///
/// This function detects which CJK scripts are present in the text and loads
/// only the necessary fonts, saving significant memory:
/// - Korean text → loads only Korean font (~15-20MB)
/// - Japanese text → loads only Japanese font (~15-20MB)
/// - Chinese text → loads only Chinese font (~15-20MB based on preference)
///
/// # Arguments
///
/// * `text` - The text to analyze for CJK scripts
/// * `ctx` - The egui context
/// * `custom_font` - Optional custom system font name
/// * `cjk_preference` - CJK font preference (used for Han-only text)
/// * `complex_script_preferences` - Optional per-script font preferences (for font rebuild)
///
/// # Returns
///
/// `true` if any new CJK fonts were loaded, `false` otherwise.
pub fn load_cjk_for_text(
    text: &str,
    ctx: &egui::Context,
    custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) -> bool {
    // Fast path: if all CJK font sets are already loaded, skip scanning text.
    let (kr_loaded, jp_loaded, sc_loaded, tc_loaded) = get_loaded_cjk_fonts();
    if kr_loaded && jp_loaded && sc_loaded && tc_loaded {
        return false;
    }

    // Detect which scripts are in the text
    let detection = detect_cjk_scripts(text);

    if !detection.has_any_cjk {
        return false;
    }

    // Determine which fonts we need to load
    let spec = CjkLoadSpec::from_detection(&detection, cjk_preference);

    // Check if we actually need to load anything new
    let needs_korean = spec.load_korean && !kr_loaded;
    let needs_japanese = spec.load_japanese && !jp_loaded;
    let needs_chinese_sc = spec.load_chinese_sc && !sc_loaded;
    let needs_chinese_tc = spec.load_chinese_tc && !tc_loaded;

    if !needs_korean && !needs_japanese && !needs_chinese_sc && !needs_chinese_tc {
        return false; // All needed fonts are already loaded
    }

    info!(
        "Lazily loading CJK fonts for detected scripts: Korean={}, Japanese={}, Han={}",
        detection.has_korean, detection.has_japanese, detection.has_han
    );

    // Rebuild fonts with the new CJK fonts
    let rendered_custom = current_rendered_custom_font_name();
    let fonts = create_font_definitions_with_cjk_spec(
        custom_font,
        rendered_custom.as_deref(),
        cjk_preference,
        &spec,
        complex_script_preferences,
    );
    ctx.set_fonts(fonts);
    bump_font_generation();
    configure_text_styles(ctx);

    // Schedule prewarm for the NEXT frame. This is critical because
    // ctx.set_fonts() only takes effect on the next egui frame. Without this,
    // galley caches get invalidated and rebuilt with the OLD fonts (squares),
    // then on the next frame the generation matches so the cache isn't
    // re-invalidated — leaving stale square glyphs in the raw editor forever.
    // The prewarm bumps font_generation a second time when fonts are active.
    schedule_prewarm();
    ctx.request_repaint();

    true
}

/// Check if text needs CJK fonts and load only the necessary ones.
///
/// This is a convenience function that combines script detection with
/// selective font loading for memory-efficient CJK support.
///
/// # Arguments
///
/// * `text` - The text to check for CJK characters
/// * `ctx` - The egui context
/// * `custom_font` - Optional custom system font name
/// * `cjk_preference` - CJK font preference for regional glyph variants
///
/// # Returns
///
/// `true` if CJK fonts were newly loaded, `false` otherwise.
pub fn check_and_load_cjk_if_needed(
    text: &str,
    ctx: &egui::Context,
    custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) -> bool {
    load_cjk_for_text(
        text,
        ctx,
        custom_font,
        cjk_preference,
        complex_script_preferences,
    )
}

/// Load only the complex script fonts needed for specific text content.
///
/// Detects which scripts are present and loads only the necessary system fonts.
/// Each script font is typically 1-5MB (much lighter than CJK fonts).
///
/// Returns `true` if any new fonts were loaded.
pub fn load_complex_script_fonts_for_text(
    text: &str,
    ctx: &egui::Context,
    custom_font: Option<&str>,
    cjk_preference: CjkFontPreference,
    complex_script_preferences: Option<&ComplexScriptFontPreferences>,
) -> bool {
    // Fast path: if all complex script fonts are already loaded, skip scanning text.
    let loaded_spec = ComplexScriptLoadSpec::from_loaded_flags();
    if loaded_spec.load_arabic
        && loaded_spec.load_bengali
        && loaded_spec.load_devanagari
        && loaded_spec.load_thai
        && loaded_spec.load_hebrew
        && loaded_spec.load_tamil
        && loaded_spec.load_georgian
        && loaded_spec.load_armenian
        && loaded_spec.load_ethiopic
        && loaded_spec.load_other_indic
        && loaded_spec.load_southeast_asian
    {
        return false;
    }

    let detection = detect_complex_scripts(text);

    if !detection.has_any {
        return false;
    }

    let spec = ComplexScriptLoadSpec::from_detection(&detection);

    if !spec.has_any_unloaded() {
        return false;
    }

    info!("Lazily loading complex script fonts for detected scripts");

    // Set atomic flags for newly detected scripts BEFORE rebuild so
    // create_font_definitions_with_cjk_spec picks them up via from_loaded_flags()
    spec.mark_loaded_flags();

    // Rebuild all font definitions — includes CJK from their atomic flags too
    let _ = are_cjk_fonts_loaded();
    let _ = are_complex_script_fonts_loaded();
    let cjk_spec = CjkLoadSpec::from_loaded_flags();

    let rendered_custom = current_rendered_custom_font_name();
    let fonts = create_font_definitions_with_cjk_spec(
        custom_font,
        rendered_custom.as_deref(),
        cjk_preference,
        &cjk_spec,
        complex_script_preferences,
    );
    ctx.set_fonts(fonts);
    bump_font_generation();
    configure_text_styles(ctx);
    schedule_prewarm();
    ctx.request_repaint();

    true
}

// ─────────────────────────────────────────────────────────────────────────────
// Helper Functions for Getting Font Families
// ─────────────────────────────────────────────────────────────────────────────

/// Get the appropriate font family for styled text based on editor font setting.
///
/// This returns the correct font variant based on bold/italic flags and the
/// user's selected editor font.
///
/// Note: Custom system fonts don't have separate bold/italic variants loaded,
/// so they use the base custom font for all styles. The OS may synthesize
/// bold/italic styles, but this depends on the specific font and platform.
pub fn get_styled_font_family(bold: bool, italic: bool, editor_font: &EditorFont) -> FontFamily {
    if let EditorFont::Custom(name) = editor_font {
        if name.trim().is_empty() {
            return get_styled_font_family(bold, italic, &EditorFont::Inter);
        }
    }
    match editor_font {
        EditorFont::JetBrainsMono => match (bold, italic) {
            (true, true) => FontFamily::Name(FONT_JETBRAINS_BOLD_ITALIC.into()),
            (true, false) => FontFamily::Name(FONT_JETBRAINS_BOLD.into()),
            (false, true) => FontFamily::Name(FONT_JETBRAINS_ITALIC.into()),
            (false, false) => FontFamily::Name(FONT_JETBRAINS.into()),
        },
        EditorFont::Inter => match (bold, italic) {
            (true, true) => FontFamily::Name(FONT_INTER_BOLD_ITALIC.into()),
            (true, false) => FontFamily::Name(FONT_INTER_BOLD.into()),
            (false, true) => FontFamily::Name(FONT_INTER_ITALIC.into()),
            (false, false) => FontFamily::Name(FONT_INTER.into()),
        },
        // Custom fonts don't have separate bold/italic variants
        // Use the custom font family which has CJK fallbacks
        EditorFont::Custom(_) => FontFamily::Name(FONT_CUSTOM.into()),
    }
}

/// Get the base font family for an editor font (regular weight, no style).
pub fn get_base_font_family(editor_font: &EditorFont) -> FontFamily {
    if let EditorFont::Custom(name) = editor_font {
        if name.trim().is_empty() {
            return get_base_font_family(&EditorFont::Inter);
        }
    }
    match editor_font {
        // Use Proportional instead of Named family because Named families
        // don't properly inherit CJK fallbacks when fonts are lazily loaded.
        // FontFamily::Proportional has CJK fonts added via add_cjk_fallbacks.
        EditorFont::Inter => FontFamily::Proportional,
        EditorFont::JetBrainsMono => FontFamily::Monospace,
        EditorFont::Custom(_) => FontFamily::Name(FONT_CUSTOM.into()),
    }
}

/// Font family for rendered-view text, honouring a separate custom preview font.
#[must_use]
pub fn get_rendered_styled_font_family(
    bold: bool,
    italic: bool,
    rendered_font: &EditorFont,
) -> FontFamily {
    if let EditorFont::Custom(name) = rendered_font {
        if name.trim().is_empty() {
            return get_styled_font_family(bold, italic, rendered_font);
        }
        return if has_rendered_custom_font_bytes() {
            FontFamily::Name(FONT_CUSTOM_RENDERED.into())
        } else {
            get_styled_font_family(bold, italic, &EditorFont::Inter)
        };
    }
    get_styled_font_family(bold, italic, rendered_font)
}

/// FontId for terminal text, using the configured custom family when loaded.
#[must_use]
pub fn terminal_font_id(size: f32) -> FontId {
    let loaded = has_terminal_font_bytes();
    terminal_font_id_with(current_terminal_font_name().as_deref(), size, loaded)
}

pub(super) fn terminal_font_id_with(name: Option<&str>, size: f32, loaded: bool) -> FontId {
    match name {
        Some(name) if !name.trim().is_empty() && loaded => {
            FontId::new(size, FontFamily::Name(FONT_TERMINAL_CUSTOM.into()))
        }
        _ => FontId::monospace(size),
    }
}

/// Create a FontId for styled text.
///
/// Convenience function that combines size with the appropriate styled font family.
pub fn styled_font_id(size: f32, bold: bool, italic: bool, editor_font: &EditorFont) -> FontId {
    FontId::new(size, get_styled_font_family(bold, italic, editor_font))
}
