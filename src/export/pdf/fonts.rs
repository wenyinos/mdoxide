//! Bundled fonts for the PDF exporter.
//!
//! We re-use the same Inter + JetBrains Mono font bytes that are already
//! `include_bytes!`-ed by `src/fonts.rs`. krilla subsets these on export,
//! so the on-disk PDF only contains the glyphs that are actually used.

use crate::fonts::{
    INTER_BOLD, INTER_BOLD_ITALIC, INTER_ITALIC, INTER_REGULAR, JETBRAINS_BOLD,
    JETBRAINS_BOLD_ITALIC, JETBRAINS_ITALIC, JETBRAINS_REGULAR, SOURCE_HAN_SANS_SC as CJK_REGULAR,
    SOURCE_HAN_SANS_SC_BOLD as CJK_BOLD,
};
use krilla::text::Font;
use std::sync::OnceLock;

static BUNDLED_PDF_FONTS: OnceLock<Result<PdfFonts, FontLoadError>> = OnceLock::new();

/// Logical text style needed by the markdown renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FontStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

/// All four variants of a single font family (regular, bold, italic, bold-italic).
#[derive(Clone)]
pub(crate) struct FontFamily {
    pub regular: Font,
    pub bold: Font,
    pub italic: Font,
    pub bold_italic: Font,
}

impl FontFamily {
    pub fn pick(&self, style: FontStyle) -> Font {
        match style {
            FontStyle::Regular => self.regular.clone(),
            FontStyle::Bold => self.bold.clone(),
            FontStyle::Italic => self.italic.clone(),
            FontStyle::BoldItalic => self.bold_italic.clone(),
        }
    }
}

/// Fonts available to the PDF exporter.
#[derive(Clone)]
pub(crate) struct PdfFonts {
    pub body: FontFamily,
    pub mono: FontFamily,
    /// Source Han Sans SC, used for runs containing CJK characters.
    pub cjk: FontFamily,
}

/// Errors produced while loading a bundled font into krilla.
#[derive(Debug, Clone, Copy)]
pub enum FontLoadError {
    /// krilla rejected the embedded TTF bytes.
    Invalid(&'static str),
}

impl std::fmt::Display for FontLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FontLoadError::Invalid(name) => {
                write!(f, "Failed to load bundled PDF font: {}", name)
            }
        }
    }
}

impl std::error::Error for FontLoadError {}

/// Build a single `krilla::text::Font` from a `&'static` byte slice without heap copying.
fn make_font(bytes: &'static [u8], name: &'static str) -> Result<Font, FontLoadError> {
    Font::new(bytes.into(), 0).ok_or(FontLoadError::Invalid(name))
}

/// Load all bundled font families into krilla `Font` handles.
///
/// Font data is borrowed directly from `&'static [u8]` (`krilla::Data::from(&'static [u8])`)
/// with zero heap copying and cached once via `OnceLock`.
pub(crate) fn load_bundled_fonts() -> Result<PdfFonts, FontLoadError> {
    BUNDLED_PDF_FONTS
        .get_or_init(|| {
            let cjk_regular = make_font(CJK_REGULAR, "SourceHanSansSC-Regular")?;
            let cjk_bold = make_font(CJK_BOLD, "SourceHanSansSC-Bold")?;
            Ok(PdfFonts {
                body: FontFamily {
                    regular: make_font(INTER_REGULAR, "Inter-Regular")?,
                    bold: make_font(INTER_BOLD, "Inter-Bold")?,
                    italic: make_font(INTER_ITALIC, "Inter-Italic")?,
                    bold_italic: make_font(INTER_BOLD_ITALIC, "Inter-BoldItalic")?,
                },
                mono: FontFamily {
                    regular: make_font(JETBRAINS_REGULAR, "JetBrainsMono-Regular")?,
                    bold: make_font(JETBRAINS_BOLD, "JetBrainsMono-Bold")?,
                    italic: make_font(JETBRAINS_ITALIC, "JetBrainsMono-Italic")?,
                    bold_italic: make_font(JETBRAINS_BOLD_ITALIC, "JetBrainsMono-BoldItalic")?,
                },
                cjk: FontFamily {
                    regular: cjk_regular.clone(),
                    bold: cjk_bold.clone(),
                    italic: cjk_regular,
                    bold_italic: cjk_bold,
                },
            })
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_fonts_load() {
        let fonts = load_bundled_fonts().expect("bundled fonts must load");
        // Sanity check via units_per_em.
        assert!(fonts.body.regular.units_per_em() > 0.0);
        assert!(fonts.mono.regular.units_per_em() > 0.0);
        assert!(fonts.cjk.regular.units_per_em() > 0.0);
        assert!(fonts.cjk.bold.units_per_em() > 0.0);
    }
}
