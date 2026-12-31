//! egui widget that renders a LaTeX formula with RaTeX and caches textures.

use std::collections::HashMap;

use eframe::egui::{self, Color32, Id, TextureHandle, TextureOptions, Ui};

use super::math_render::render_latex;

const MAX_MATH_CACHE_ENTRIES: usize = 256;

/// Cache key: formula plus the parameters that affect the bitmap.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MathKey {
    latex: String,
    color: [u8; 3],
    size_tenths: u32,
    dpr_tenths: u32,
}

/// A rendered formula texture plus the logical metrics needed for layout.
#[derive(Clone)]
pub struct MathImage {
    pub texture: TextureHandle,
    /// Logical width in points.
    pub width: f32,
    /// Logical height in points.
    pub height: f32,
    /// Distance from the image top to the formula baseline, in points.
    pub baseline_from_top: f32,
}

#[derive(Clone)]
struct MathCacheEntry<T> {
    value: Option<T>,
    last_used: u64,
}

#[derive(Clone)]
struct MathCache<T = MathImage> {
    entries: HashMap<MathKey, MathCacheEntry<T>>,
    tick: u64,
}

impl<T> Default for MathCache<T> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            tick: 0,
        }
    }
}

impl<T: Clone> MathCache<T> {
    fn get(&mut self, key: &MathKey) -> Option<Option<T>> {
        let entry = self.entries.get_mut(key)?;
        self.tick = self.tick.wrapping_add(1);
        entry.last_used = self.tick;
        Some(entry.value.clone())
    }

    fn insert(&mut self, key: MathKey, value: Option<T>) {
        if !self.entries.contains_key(&key) {
            while self.entries.len() >= MAX_MATH_CACHE_ENTRIES {
                let oldest = self
                    .entries
                    .iter()
                    .min_by_key(|(_, entry)| entry.last_used)
                    .map(|(k, _)| k.clone());
                if let Some(oldest_key) = oldest {
                    self.entries.remove(&oldest_key);
                } else {
                    break;
                }
            }
        }
        self.tick = self.tick.wrapping_add(1);
        self.entries.insert(
            key,
            MathCacheEntry {
                value,
                last_used: self.tick,
            },
        );
    }
}

fn cache_id() -> Id {
    Id::new("mdoxide_math_textures")
}

/// egui temp-data key for the current inline row ascent.
///
/// Set by `render_inline_content` when a paragraph contains inline math so
/// neighbouring text can share the formula baseline.
pub(crate) fn math_row_ascent_id() -> Id {
    Id::new("mdoxide_math_row_ascent")
}

fn make_key(latex: &str, font_size: f32, color: Color32, dpr: f32) -> MathKey {
    MathKey {
        latex: latex.to_string(),
        color: [color.r(), color.g(), color.b()],
        size_tenths: (font_size * 10.0).round().max(60.0) as u32,
        dpr_tenths: (dpr * 10.0).round() as u32,
    }
}

/// Return the cached texture for `latex`, rendering it on first use.
///
/// `None` means RaTeX rejected the formula (the negative result is cached to
/// avoid retrying every frame).
pub fn math_image(ui: &Ui, latex: &str, font_size: f32, color: Color32) -> Option<MathImage> {
    let dpr = ui.ctx().pixels_per_point().clamp(1.0, 4.0);
    let key = make_key(latex, font_size, color, dpr);

    let cached = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<MathCache<MathImage>>(cache_id())
            .get(&key)
    });

    match cached {
        Some(Some(image)) => Some(image),
        Some(None) => None,
        None => {
            let rendered = render_texture(ui, latex, font_size, color, dpr);
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<MathCache<MathImage>>(cache_id())
                    .insert(key, rendered.clone());
            });
            rendered
        }
    }
}

/// Return the baseline offset for `latex`, rendering/caching it on demand.
pub fn math_baseline(ui: &Ui, latex: &str, font_size: f32, color: Color32) -> Option<f32> {
    math_image(ui, latex, font_size, color).map(|image| image.baseline_from_top)
}

/// Render `latex` inline (or centred when `display` is true).
///
/// Falls back to a monospace rendering of the raw formula when RaTeX rejects it.
pub fn show_math(ui: &mut Ui, latex: &str, display: bool, font_size: f32, color: Color32) {
    let Some(image) = math_image(ui, latex, font_size, color) else {
        fallback(ui, latex, display, font_size, color);
        return;
    };

    if display {
        let avail = ui.available_width().max(1.0);
        let scale = (avail / image.width.max(1.0)).min(1.0);
        let size = egui::vec2(image.width.max(1.0) * scale, image.height.max(1.0) * scale);
        ui.vertical_centered(|ui| {
            ui.add(egui::Image::new(&image.texture).fit_to_exact_size(size));
        });
    } else {
        let size = egui::vec2(image.width.max(1.0), image.height.max(1.0));
        ui.add(egui::Image::new(&image.texture).fit_to_exact_size(size));
    }
}

/// Render an inline formula aligned to the surrounding text baseline.
///
/// Display math breaks the current row, centres itself in the available width,
/// and starts a new row. Inline math pads its top so its baseline matches the
/// row ascent stored by `render_inline_content`.
pub fn show_math_inline(ui: &mut Ui, latex: &str, display: bool, font_size: f32, color: Color32) {
    let Some(image) = math_image(ui, latex, font_size, color) else {
        fallback(ui, latex, display, font_size, color);
        return;
    };

    if display {
        ui.end_row();
        let avail = ui.available_width().max(1.0);
        let scale = (avail / image.width.max(1.0)).min(1.0);
        let width = image.width.max(1.0) * scale;
        let height = image.height.max(1.0) * scale;
        let left = ((avail - width) * 0.5).max(0.0);
        if left > 0.0 {
            ui.add_space(left);
        }
        ui.add(egui::Image::new(&image.texture).fit_to_exact_size(egui::vec2(width, height)));
        ui.end_row();
        return;
    }

    let row_ascent = ui.ctx().data(|data| {
        data.get_temp::<f32>(math_row_ascent_id())
            .unwrap_or(image.baseline_from_top)
    });
    let pad = (row_ascent - image.baseline_from_top).max(0.0);
    let width = image.width.max(1.0);
    let height = image.height.max(1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, pad + height), egui::Sense::hover());
    let image_rect =
        egui::Rect::from_min_size(rect.min + egui::vec2(0.0, pad), egui::vec2(width, height));
    ui.painter().image(
        image.texture.id(),
        image_rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn render_texture(
    ui: &Ui,
    latex: &str,
    font_size: f32,
    color: Color32,
    dpr: f32,
) -> Option<MathImage> {
    let rendered = match render_latex(latex, font_size, [color.r(), color.g(), color.b()], dpr) {
        Ok(rendered) => rendered,
        Err(err) => {
            log::debug!("RaTeX failed for {latex:?}: {err}");
            return None;
        }
    };

    let decoded = image::load_from_memory(&rendered.png).ok()?.to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
    let name = format!("math:{}", latex.chars().take(24).collect::<String>());
    let texture = ui.ctx().load_texture(name, image, TextureOptions::LINEAR);

    Some(MathImage {
        texture,
        width: rendered.width,
        height: rendered.height,
        baseline_from_top: rendered.baseline_from_top,
    })
}

fn fallback(ui: &mut Ui, latex: &str, display: bool, font_size: f32, color: Color32) {
    let text = if display {
        format!("$${latex}$$")
    } else {
        format!("${latex}$")
    };
    if display {
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(text)
                    .monospace()
                    .size(font_size)
                    .color(color),
            );
        });
    } else {
        ui.label(
            egui::RichText::new(text)
                .monospace()
                .size(font_size)
                .color(color),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_key(i: usize) -> MathKey {
        MathKey {
            latex: format!("x_{i}"),
            color: [255, 255, 255],
            size_tenths: 140,
            dpr_tenths: 10,
        }
    }

    #[test]
    fn math_cache_enforces_capacity_and_caches_negative_results() {
        let mut cache: MathCache<u32> = MathCache::default();
        for i in 0..(MAX_MATH_CACHE_ENTRIES + 32) {
            let value = if i % 2 == 0 { Some(i as u32) } else { None };
            cache.insert(make_key(i), value);
        }

        assert_eq!(cache.entries.len(), MAX_MATH_CACHE_ENTRIES);
        // Earliest entries should have been evicted.
        assert_eq!(cache.get(&make_key(0)), None);
        // Negative result (`None`) is still cached for recent odd entries.
        assert_eq!(
            cache.get(&make_key(MAX_MATH_CACHE_ENTRIES + 31)),
            Some(None)
        );
        assert_eq!(
            cache.get(&make_key(MAX_MATH_CACHE_ENTRIES + 30)),
            Some(Some((MAX_MATH_CACHE_ENTRIES + 30) as u32))
        );
    }
}
