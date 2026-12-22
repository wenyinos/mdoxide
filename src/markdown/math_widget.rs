//! egui widget that renders a LaTeX formula with RaTeX and caches textures.

use std::collections::HashMap;

use eframe::egui::{self, Color32, Id, TextureHandle, TextureOptions, Ui};

use super::math_render::render_latex_png;

const MAX_MATH_CACHE_ENTRIES: usize = 256;

/// Cache key: formula plus the parameters that affect the bitmap.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MathKey {
    latex: String,
    color: [u8; 3],
    size_tenths: u32,
    dpr_tenths: u32,
}

#[derive(Clone)]
struct MathCacheEntry<T> {
    value: Option<T>,
    last_used: u64,
}

#[derive(Clone)]
struct MathCache<T = TextureHandle> {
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

/// Render `latex` inline (or centred when `display` is true).
///
/// Falls back to a monospace rendering of the raw formula when RaTeX rejects it.
pub fn show_math(ui: &mut Ui, latex: &str, display: bool, font_size: f32, color: Color32) {
    let dpr = ui.ctx().pixels_per_point().clamp(1.0, 4.0);
    let key = MathKey {
        latex: latex.to_string(),
        color: [color.r(), color.g(), color.b()],
        size_tenths: (font_size * 10.0).round().max(60.0) as u32,
        dpr_tenths: (dpr * 10.0).round() as u32,
    };

    let cached = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<MathCache<TextureHandle>>(cache_id())
            .get(&key)
    });

    let texture = match cached {
        Some(Some(texture)) => texture,
        Some(None) => {
            fallback(ui, latex, display, font_size, color);
            return;
        }
        None => {
            let rendered = render_texture(ui, latex, font_size, color, dpr);
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<MathCache<TextureHandle>>(cache_id())
                    .insert(key, rendered.clone());
            });
            match rendered {
                Some(texture) => texture,
                None => {
                    fallback(ui, latex, display, font_size, color);
                    return;
                }
            }
        }
    };

    let logical = texture.size_vec2() / dpr;
    let image = egui::Image::new(&texture).fit_to_exact_size(logical);
    if display {
        ui.vertical_centered(|ui| {
            ui.add(image);
        });
    } else {
        ui.add(image);
    }
}

fn render_texture(
    ui: &mut Ui,
    latex: &str,
    font_size: f32,
    color: Color32,
    dpr: f32,
) -> Option<TextureHandle> {
    let png = match render_latex_png(latex, font_size, [color.r(), color.g(), color.b()], dpr) {
        Ok(png) => png,
        Err(err) => {
            log::debug!("RaTeX failed for {latex:?}: {err}");
            return None;
        }
    };

    let decoded = image::load_from_memory(&png).ok()?.to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
    let name = format!("math:{}", latex.chars().take(24).collect::<String>());
    Some(ui.ctx().load_texture(name, image, TextureOptions::LINEAR))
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
