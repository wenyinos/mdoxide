//! Image and PDF viewer tab rendering and texture/raster caches.

use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// Image Viewer Texture Cache
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct ImageViewerTexture {
    texture: Option<egui::TextureHandle>,
    width: u32,
    height: u32,
    error: Option<String>,
}

fn load_viewer_image(ctx: &egui::Context, path: &Path) -> Result<ImageViewerTexture, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| t!("error.read_failed", error = e.to_string()).to_string())?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| t!("error.decode_failed", error = e.to_string()).to_string())?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();

    let pixels: Vec<egui::Color32> = rgba
        .pixels()
        .map(|p| egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
        .collect();

    let color_image = egui::ColorImage {
        size: [width as usize, height as usize],
        source_size: egui::vec2(width as f32, height as f32),
        pixels,
    };

    let texture_name = format!("img_viewer_{}", path.display());
    let texture = ctx.load_texture(&texture_name, color_image, egui::TextureOptions::LINEAR);

    Ok(ImageViewerTexture {
        texture: Some(texture),
        width,
        height,
        error: None,
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// PDF Viewer Texture Cache
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub(crate) struct PdfPageTexture {
    texture: Option<egui::TextureHandle>,
    width: u32,
    height: u32,
    zoom_key: u32,
    error: Option<String>,
}

pub(crate) struct PdfPageRaster {
    page_index: usize,
    zoom_key: u32,
    color_image: Option<egui::ColorImage>,
    width: u32,
    height: u32,
    error: Option<String>,
}

#[derive(Default)]
pub(crate) struct PdfTabRuntime {
    pub pdf: Option<std::sync::Arc<hayro::hayro_interpret::hayro_syntax::Pdf>>,
    pub parse_rx: Option<
        std::sync::mpsc::Receiver<
            Result<std::sync::Arc<hayro::hayro_interpret::hayro_syntax::Pdf>, String>,
        >,
    >,
    /// Bounded GPU texture cache: keeps only pages within `current_page ± 2` for `cached_zoom_key`.
    pub page_textures: std::collections::HashMap<usize, PdfPageTexture>,
    pub inflight_render: Option<((usize, u32), std::sync::mpsc::Receiver<PdfPageRaster>)>,
    pub cached_zoom_key: u32,
}

fn clamp_pdf_target_pixels(base_w: f32, base_h: f32, zoom: f32) -> (u16, u16, f32, f32) {
    const MAX_DIM: f32 = 4096.0;
    const MAX_PIXELS: f32 = 16_000_000.0;

    if base_w <= 0.0 || base_h <= 0.0 {
        return (1, 1, zoom, zoom);
    }

    let raw_w = (base_w * zoom).floor().max(1.0);
    let raw_h = (base_h * zoom).floor().max(1.0);

    let mut eff_scale = 1.0_f32;
    if raw_w > MAX_DIM || raw_h > MAX_DIM {
        eff_scale = eff_scale.min(MAX_DIM / raw_w).min(MAX_DIM / raw_h);
    }
    let total_pixels = (raw_w * eff_scale) * (raw_h * eff_scale);
    if total_pixels > MAX_PIXELS {
        eff_scale *= (MAX_PIXELS / total_pixels).sqrt();
    }

    let target_w = ((raw_w * eff_scale).floor() as u32).clamp(1, 4096) as u16;
    let target_h = ((raw_h * eff_scale).floor() as u32).clamp(1, 4096) as u16;
    let actual_x_scale = target_w as f32 / base_w;
    let actual_y_scale = target_h as f32 / base_h;
    (target_w, target_h, actual_x_scale, actual_y_scale)
}

fn rasterize_pdf_page(
    pdf: &hayro::hayro_interpret::hayro_syntax::Pdf,
    page_index: usize,
    zoom: f32,
    zoom_key: u32,
) -> PdfPageRaster {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::RenderSettings;

    let pages = pdf.pages();
    if page_index >= pages.len() {
        return PdfPageRaster {
            page_index,
            zoom_key,
            color_image: None,
            width: 0,
            height: 0,
            error: Some(format!(
                "Page {} out of range (total: {})",
                page_index + 1,
                pages.len()
            )),
        };
    }

    let page = &pages[page_index];
    let (base_w, base_h) = page.render_dimensions();
    let (target_w, target_h, x_scale, y_scale) = clamp_pdf_target_pixels(base_w, base_h, zoom);

    let interpreter_settings = InterpreterSettings::default();
    let render_settings = RenderSettings {
        x_scale,
        y_scale,
        width: Some(target_w),
        height: Some(target_h),
        bg_color: {
            use hayro::vello_cpu::color::{AlphaColor, Srgb};
            AlphaColor::<Srgb>::new([1.0, 1.0, 1.0, 1.0])
        },
    };

    let pixmap = hayro::render(page, &interpreter_settings, &render_settings);
    let width = pixmap.width() as u32;
    let height = pixmap.height() as u32;

    let rgba_data = pixmap.data_as_u8_slice();
    let pixels: Vec<egui::Color32> = rgba_data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| egui::Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3]))
        .collect();

    let color_image = egui::ColorImage {
        size: [width as usize, height as usize],
        source_size: egui::vec2(width as f32, height as f32),
        pixels,
    };

    PdfPageRaster {
        page_index,
        zoom_key,
        color_image: Some(color_image),
        width,
        height,
        error: None,
    }
}

impl MDOxideApp {
    // ─────────────────────────────────────────────────────────────────────────
    // Image Viewer Tab
    // ─────────────────────────────────────────────────────────────────────────

    pub(super) fn render_image_viewer_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let active_idx = self.state.active_tab_index();

        let (path, viewer_state) = {
            let tab = match self.state.tab(active_idx) {
                Some(t) => t,
                None => return,
            };
            let path = match tab.path.clone() {
                Some(p) => p,
                None => return,
            };
            let vs = match &tab.kind {
                TabKind::ImageViewer(vs) => vs.clone(),
                _ => return,
            };
            (path, vs)
        };

        let cache_id = egui::Id::new("image_viewer_texture").with(&path);
        let cached: Option<ImageViewerTexture> = ui.data(|d| d.get_temp(cache_id));

        let load_result = cached.unwrap_or_else(|| match load_viewer_image(ctx, &path) {
            Ok(tex) => {
                ui.data_mut(|d| d.insert_temp(cache_id, tex.clone()));
                tex
            }
            Err(msg) => {
                let failed = ImageViewerTexture {
                    texture: None,
                    width: 0,
                    height: 0,
                    error: Some(msg),
                };
                ui.data_mut(|d| d.insert_temp(cache_id, failed.clone()));
                failed
            }
        });

        // Update dimensions in tab state if loaded and not yet set
        if load_result.texture.is_some() {
            if let Some(tab) = self.state.tab_mut(active_idx) {
                if let TabKind::ImageViewer(ref mut vs) = tab.kind {
                    if vs.dimensions.is_none() {
                        vs.dimensions = Some((load_result.width, load_result.height));
                    }
                }
            }
        }

        if let Some(ref error_msg) = load_result.error {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(
                        t!("error.load_image_failed", error = error_msg).to_string(),
                    )
                    .color(ui.visuals().error_fg_color)
                    .size(16.0),
                );
            });
            return;
        }

        let texture = match load_result.texture {
            Some(ref t) => t,
            None => return,
        };

        let available = ui.available_size();
        let img_w = load_result.width as f32;
        let img_h = load_result.height as f32;

        // Read current zoom from tab
        let mut zoom = viewer_state.zoom;
        let fitted = viewer_state.fitted;

        // Fit-to-window on first render
        if !fitted && img_w > 0.0 && img_h > 0.0 {
            let scale_x = available.x / img_w;
            let scale_y = (available.y - 30.0) / img_h; // reserve space for metadata bar
            zoom = scale_x.min(scale_y).min(1.0); // don't upscale beyond 1:1
            if let Some(tab) = self.state.tab_mut(active_idx) {
                if let TabKind::ImageViewer(ref mut vs) = tab.kind {
                    vs.zoom = zoom;
                    vs.fitted = true;
                }
            }
        }

        // Handle Ctrl+Scroll zoom via raw MouseWheel events
        // (smooth_scroll_delta is consumed by egui's global gui_zoom when Ctrl is held)
        let wheel_delta: Option<f32> = ui.input(|i| {
            if !i.modifiers.command {
                return None;
            }
            for event in &i.events {
                if let egui::Event::MouseWheel { delta, .. } = event {
                    if delta.y.abs() > 0.01 {
                        return Some(delta.y);
                    }
                }
            }
            None
        });
        if let Some(delta) = wheel_delta {
            let zoom_factor = if delta > 0.0 { 1.1 } else { 1.0 / 1.1 };
            zoom = (zoom * zoom_factor).clamp(0.1, 10.0);
            if let Some(tab) = self.state.tab_mut(active_idx) {
                if let TabKind::ImageViewer(ref mut vs) = tab.kind {
                    vs.zoom = zoom;
                }
            }
            // Consume the events so egui's global zoom doesn't also fire
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(e, egui::Event::MouseWheel { modifiers, .. } if modifiers.command)
                });
            });
        }

        let display_w = img_w * zoom;
        let display_h = img_h * zoom;

        // Scrollable area for the image
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .max_height(available.y - 28.0)
            .show(ui, |ui| {
                let content_size = egui::vec2(display_w, display_h);

                // Center the image if smaller than available space
                let padding_x = ((ui.available_width() - content_size.x) / 2.0).max(0.0);
                let padding_y = ((ui.available_height() - content_size.y) / 2.0).max(0.0);

                if padding_y > 0.0 {
                    ui.add_space(padding_y);
                }

                ui.horizontal(|ui| {
                    if padding_x > 0.0 {
                        ui.add_space(padding_x);
                    }
                    let sized = egui::load::SizedTexture::new(
                        texture.id(),
                        egui::Vec2::new(display_w, display_h),
                    );
                    ui.add(egui::Image::from_texture(sized));
                });
            });

        // Metadata bar at the bottom
        let file_size = viewer_state.file_size;
        let format_label = &viewer_state.format_label;
        let dims_text = if let Some((w, h)) = viewer_state.dimensions {
            format!("{} x {}", w, h)
        } else {
            "Loading...".to_string()
        };
        let size_text = if file_size >= 1_048_576 {
            format!("{:.1} MB", file_size as f64 / 1_048_576.0)
        } else {
            format!("{:.1} KB", file_size as f64 / 1024.0)
        };
        let zoom_pct = (zoom * 100.0).round() as u32;

        ui.separator();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.label(
                egui::RichText::new(format!(
                    "{}  |  {}  |  {}  |  {}%",
                    dims_text, format_label, size_text, zoom_pct
                ))
                .small()
                .color(ui.visuals().text_color().gamma_multiply(0.7)),
            );
        });
    }

    // ─────────────────────────────────────────────────────────────────────────
    // PDF Viewer Tab
    // ─────────────────────────────────────────────────────────────────────────

    pub(super) fn render_pdf_viewer_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let active_idx = self.state.active_tab_index();

        let (tab_id, path, mut viewer_state) = {
            let tab = match self.state.tab(active_idx) {
                Some(t) => t,
                None => return,
            };
            let path = match tab.path.clone() {
                Some(p) => p,
                None => return,
            };
            let vs = match &tab.kind {
                TabKind::PdfViewer(vs) => vs.clone(),
                _ => return,
            };
            (tab.id, path, vs)
        };

        let runtime = self.pdf_runtimes.entry(tab_id).or_default();

        // Kick off background PDF read + parse if not yet loaded
        if runtime.pdf.is_none() && runtime.parse_rx.is_none() && viewer_state.error.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            runtime.parse_rx = Some(rx);
            let bg_path = path.clone();
            let bg_ctx = ctx.clone();
            std::thread::spawn(move || {
                let res = std::fs::read(&bg_path)
                    .map_err(|e| t!("error.read_file_failed", error = e.to_string()).to_string())
                    .and_then(|bytes| {
                        let data = std::sync::Arc::new(bytes);
                        hayro::hayro_interpret::hayro_syntax::Pdf::new(data)
                            .map(std::sync::Arc::new)
                            .map_err(|e| {
                                t!("error.parse_pdf_failed", error = format!("{:?}", e)).to_string()
                            })
                    });
                let _ = tx.send(res);
                bg_ctx.request_repaint();
            });
            if let Some(tab) = self.state.tab_mut(active_idx) {
                if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                    vs.loading = true;
                }
            }
            viewer_state.loading = true;
        }

        // Poll background PDF parse result
        if let Some(rx) = runtime.parse_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(pdf)) => {
                    let count = pdf.pages().len();
                    runtime.pdf = Some(pdf);
                    runtime.parse_rx = None;
                    viewer_state.page_count = count;
                    viewer_state.loading = false;
                    viewer_state.error = None;
                    if let Some(tab) = self.state.tab_mut(active_idx) {
                        if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                            vs.page_count = count;
                            vs.loading = false;
                            vs.error = None;
                        }
                    }
                }
                Ok(Err(err_msg)) => {
                    runtime.parse_rx = None;
                    viewer_state.loading = false;
                    viewer_state.error = Some(err_msg.clone());
                    if let Some(tab) = self.state.tab_mut(active_idx) {
                        if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                            vs.loading = false;
                            vs.error = Some(err_msg);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    runtime.parse_rx = None;
                    viewer_state.loading = false;
                    let err_msg = "PDF background parser disconnected".to_string();
                    viewer_state.error = Some(err_msg.clone());
                    if let Some(tab) = self.state.tab_mut(active_idx) {
                        if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                            vs.loading = false;
                            vs.error = Some(err_msg);
                        }
                    }
                }
            }
        }

        // Show error overlay if PDF failed to load
        if let Some(ref error_msg) = viewer_state.error {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(t!("error.load_pdf_failed", error = error_msg).to_string())
                        .color(ui.visuals().error_fg_color)
                        .size(16.0),
                );
            });
            return;
        }

        if viewer_state.loading || runtime.pdf.is_none() {
            ui.centered_and_justified(|ui| {
                ui.spinner();
            });
            return;
        }

        if viewer_state.page_count == 0 {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(t!("editor.pdf_no_pages"))
                        .color(ui.visuals().error_fg_color)
                        .size(16.0),
                );
            });
            return;
        }

        let pdf = runtime.pdf.as_ref().unwrap().clone();
        let current_page = viewer_state.current_page;
        let page_count = viewer_state.page_count;
        let mut zoom = viewer_state.zoom;
        let available = ui.available_size();

        // Zero-rasterization fit-to-window on first render using `page.render_dimensions()`
        if !viewer_state.fitted {
            if let Some(page) = pdf.pages().get(current_page) {
                let (base_w, base_h) = page.render_dimensions();
                if base_w > 0.0 && base_h > 0.0 {
                    let scale_x = available.x / base_w;
                    let scale_y = (available.y - 60.0).max(1.0) / base_h;
                    zoom = scale_x.min(scale_y).min(1.0).clamp(0.1, 4.0);
                }
            }
            if let Some(tab) = self.state.tab_mut(active_idx) {
                if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                    vs.zoom = zoom;
                    vs.fitted = true;
                }
            }
        }

        let zoom_key = (zoom * 100.0).round() as u32;

        // Clear old textures immediately when zoom changes, and retain only current_page ± 2
        if runtime.cached_zoom_key != zoom_key {
            runtime.page_textures.clear();
            runtime.cached_zoom_key = zoom_key;
        }
        let min_keep = current_page.saturating_sub(2);
        let max_keep = current_page.saturating_add(2);
        runtime
            .page_textures
            .retain(|&p, tex| p >= min_keep && p <= max_keep && tex.zoom_key == zoom_key);

        // Poll background rasterization result
        if let Some(((req_page, req_zoom_key), rx)) = runtime.inflight_render.as_ref() {
            let req_page = *req_page;
            let req_zoom_key = *req_zoom_key;
            match rx.try_recv() {
                Ok(raster) => {
                    runtime.inflight_render = None;
                    if raster.zoom_key == zoom_key
                        && raster.page_index >= min_keep
                        && raster.page_index <= max_keep
                    {
                        let texture = raster.color_image.map(|img| {
                            let name = format!(
                                "pdf_page_{}_{}_{}",
                                tab_id, raster.page_index, raster.zoom_key
                            );
                            ctx.load_texture(&name, img, egui::TextureOptions::LINEAR)
                        });
                        runtime.page_textures.insert(
                            raster.page_index,
                            PdfPageTexture {
                                texture,
                                width: raster.width,
                                height: raster.height,
                                zoom_key: raster.zoom_key,
                                error: raster.error,
                            },
                        );
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    let _ = (req_page, req_zoom_key);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    runtime.inflight_render = None;
                }
            }
        }

        // Spawn background rasterization if current page is not cached at this zoom
        let cached_tex = runtime.page_textures.get(&current_page).cloned();
        if cached_tex.is_none() {
            let already_inflight = runtime
                .inflight_render
                .as_ref()
                .map(|(k, _)| *k == (current_page, zoom_key))
                .unwrap_or(false);
            if !already_inflight {
                let (tx, rx) = std::sync::mpsc::channel();
                runtime.inflight_render = Some(((current_page, zoom_key), rx));
                let bg_pdf = pdf.clone();
                let bg_ctx = ctx.clone();
                std::thread::spawn(move || {
                    let raster = rasterize_pdf_page(&bg_pdf, current_page, zoom, zoom_key);
                    let _ = tx.send(raster);
                    bg_ctx.request_repaint();
                });
            }
        }

        // Handle Ctrl+Scroll zoom via raw MouseWheel events
        // (smooth_scroll_delta is consumed by egui's global gui_zoom when Ctrl is held)
        let wheel_delta: Option<f32> = ui.input(|i| {
            if !i.modifiers.command {
                return None;
            }
            for event in &i.events {
                if let egui::Event::MouseWheel { delta, .. } = event {
                    if delta.y.abs() > 0.01 {
                        return Some(delta.y);
                    }
                }
            }
            None
        });
        if let Some(delta) = wheel_delta {
            let zoom_factor = if delta > 0.0 { 1.1 } else { 1.0 / 1.1 };
            let new_zoom = (zoom * zoom_factor).clamp(0.5, 4.0);
            if (new_zoom - zoom).abs() > 0.001 {
                zoom = new_zoom;
                if let Some(tab) = self.state.tab_mut(active_idx) {
                    if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                        vs.zoom = zoom;
                    }
                }
                // Consume the events so egui's global zoom doesn't also fire
                ui.input_mut(|i| {
                    i.events.retain(|e| {
                        !matches!(e, egui::Event::MouseWheel { modifiers, .. } if modifiers.command)
                    });
                });
                ctx.request_repaint();
                return;
            }
        }

        // Handle keyboard navigation
        let (prev_pressed, next_pressed) = ui.input(|i| {
            let prev = i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::PageUp);
            let next = i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::PageDown);
            (prev, next)
        });

        if prev_pressed && current_page > 0 {
            if let Some(tab) = self.state.tab_mut(active_idx) {
                if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                    vs.current_page = current_page - 1;
                    vs.fitted = false;
                }
            }
            ctx.request_repaint();
            return;
        }

        if next_pressed && current_page + 1 < page_count {
            if let Some(tab) = self.state.tab_mut(active_idx) {
                if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                    vs.current_page = current_page + 1;
                    vs.fitted = false;
                }
            }
            ctx.request_repaint();
            return;
        }

        if let Some(ref page_texture) = cached_tex {
            if let Some(ref error_msg) = page_texture.error {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new(
                            t!("error.render_page_failed", error = error_msg).to_string(),
                        )
                        .color(ui.visuals().error_fg_color)
                        .size(16.0),
                    );
                });
                return;
            }

            if let Some(ref texture) = page_texture.texture {
                let display_w = page_texture.width as f32;
                let display_h = page_texture.height as f32;

                // Scrollable area for the page
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height((available.y - 36.0).max(1.0))
                    .show(ui, |ui| {
                        let content_size = egui::vec2(display_w, display_h);
                        let padding_x = ((ui.available_width() - content_size.x) / 2.0).max(0.0);
                        let padding_y = ((ui.available_height() - content_size.y) / 2.0).max(0.0);

                        if padding_y > 0.0 {
                            ui.add_space(padding_y);
                        }

                        ui.horizontal(|ui| {
                            if padding_x > 0.0 {
                                ui.add_space(padding_x);
                            }
                            let sized = egui::load::SizedTexture::new(
                                texture.id(),
                                egui::Vec2::new(display_w, display_h),
                            );
                            ui.add(egui::Image::from_texture(sized));
                        });
                    });
            }
        } else {
            // While background rasterization is in flight, reserve the scroll area height
            egui::Frame::NONE.show(ui, |ui| {
                ui.set_min_size(egui::vec2(available.x, (available.y - 36.0).max(1.0)));
                ui.centered_and_justified(|ui| {
                    ui.spinner();
                });
            });
        }

        // Navigation + metadata bar at the bottom
        ui.separator();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            let prev_enabled = current_page > 0;
            if ui
                .add_enabled(prev_enabled, egui::Button::new("\u{25C0}").small())
                .clicked()
            {
                if let Some(tab) = self.state.tab_mut(active_idx) {
                    if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                        vs.current_page = current_page.saturating_sub(1);
                        vs.fitted = false;
                    }
                }
                ctx.request_repaint();
            }

            ui.label(egui::RichText::new(format!("{} / {}", current_page + 1, page_count)).small());

            let next_enabled = current_page + 1 < page_count;
            if ui
                .add_enabled(next_enabled, egui::Button::new("\u{25B6}").small())
                .clicked()
            {
                if let Some(tab) = self.state.tab_mut(active_idx) {
                    if let TabKind::PdfViewer(ref mut vs) = tab.kind {
                        vs.current_page = current_page + 1;
                        vs.fitted = false;
                    }
                }
                ctx.request_repaint();
            }

            ui.separator();

            let size_text = if viewer_state.file_size >= 1_048_576 {
                format!("{:.1} MB", viewer_state.file_size as f64 / 1_048_576.0)
            } else {
                format!("{:.1} KB", viewer_state.file_size as f64 / 1024.0)
            };
            let zoom_pct = (zoom * 100.0).round() as u32;

            ui.label(
                egui::RichText::new(
                    t!("viewer.pdf_status", size = size_text, zoom = zoom_pct).to_string(),
                )
                .small()
                .color(ui.visuals().text_color().gamma_multiply(0.7)),
            );
        });
    }
}
