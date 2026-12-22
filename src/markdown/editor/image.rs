#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::only_used_in_recursion)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::needless_range_loop)]

use super::*;

// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
// Image Rendering
// â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

pub(super) const MAX_IMAGE_CACHE_BYTES: usize = 128 * 1024 * 1024;
pub(super) const MAX_IMAGE_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub(super) const MAX_IMAGE_DECODED_PIXELS: u64 = 16_000_000;
pub(super) const MAX_IMAGE_PATH_CACHE_ENTRIES: usize = 512;

/// Cached image data stored in the bounded LRU image cache.
#[derive(Clone)]
pub(super) struct CachedImageTexture {
    pub(super) texture: TextureHandle,
    pub(super) original_width: u32,
    pub(super) original_height: u32,
}

#[derive(Clone)]
pub(super) enum ImageCacheState {
    Loading,
    Ready { image: ColorImage, byte_size: usize },
    Loaded(CachedImageTexture),
    Failed(String),
}

pub(super) struct ImageLruEntry {
    pub(super) state: ImageCacheState,
    pub(super) byte_size: usize,
    pub(super) last_used: u64,
}

#[derive(Default)]
pub(super) struct BoundedImageCache {
    pub(super) entries: std::collections::HashMap<PathBuf, ImageLruEntry>,
    pub(super) total_bytes: usize,
    pub(super) tick: u64,
}

impl BoundedImageCache {
    pub(super) fn touch_or_state(&mut self, path: &Path) -> Option<ImageCacheState> {
        let entry = self.entries.get_mut(path)?;
        self.tick = self.tick.wrapping_add(1);
        entry.last_used = self.tick;
        Some(entry.state.clone())
    }

    pub(super) fn evict_if_needed(&mut self, incoming_bytes: usize, keep_path: &Path) {
        while self.total_bytes.saturating_add(incoming_bytes) > MAX_IMAGE_CACHE_BYTES {
            let oldest = self
                .entries
                .iter()
                .filter(|(k, e)| {
                    k.as_path() != keep_path && !matches!(e.state, ImageCacheState::Loading)
                })
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone());
            let Some(victim) = oldest else {
                break;
            };
            if let Some(removed) = self.entries.remove(&victim) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.byte_size);
            }
        }
    }

    pub(super) fn set_entry(&mut self, path: PathBuf, state: ImageCacheState, byte_size: usize) {
        if let Some(prev) = self.entries.remove(&path) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.byte_size);
        }
        self.evict_if_needed(byte_size, &path);
        self.tick = self.tick.wrapping_add(1);
        self.total_bytes = self.total_bytes.saturating_add(byte_size);
        self.entries.insert(
            path,
            ImageLruEntry {
                state,
                byte_size,
                last_used: self.tick,
            },
        );
    }
}

pub(super) fn global_image_cache() -> &'static std::sync::Mutex<BoundedImageCache> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<BoundedImageCache>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(BoundedImageCache::default()))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ImagePathCacheKey {
    pub(super) url: String,
    pub(super) current_dir: Option<PathBuf>,
    pub(super) workspace_root: Option<PathBuf>,
}

pub(super) struct ImagePathCacheEntry {
    pub(super) resolved: Option<PathBuf>,
    pub(super) last_used: u64,
}

#[derive(Default)]
pub(super) struct ImagePathCache {
    pub(super) entries: std::collections::HashMap<ImagePathCacheKey, ImagePathCacheEntry>,
    pub(super) tick: u64,
}

pub(super) fn resolve_image_path_cached(
    url: &str,
    current_dir: Option<&Path>,
    workspace_root: Option<&Path>,
) -> Option<PathBuf> {
    static PATH_CACHE: std::sync::OnceLock<std::sync::Mutex<ImagePathCache>> =
        std::sync::OnceLock::new();
    let cache = PATH_CACHE.get_or_init(|| std::sync::Mutex::new(ImagePathCache::default()));
    let key = ImagePathCacheKey {
        url: url.to_string(),
        current_dir: current_dir.map(|p| p.to_path_buf()),
        workspace_root: workspace_root.map(|p| p.to_path_buf()),
    };

    if let Ok(mut guard) = cache.lock() {
        let state = &mut *guard;
        if let Some(entry) = state.entries.get_mut(&key) {
            let resolved = entry.resolved.clone();
            state.tick = state.tick.wrapping_add(1);
            entry.last_used = state.tick;
            return resolved;
        }
    }

    let resolved = resolve_image_path(url, current_dir, workspace_root);

    if let Ok(mut guard) = cache.lock() {
        if !guard.entries.contains_key(&key) {
            while guard.entries.len() >= MAX_IMAGE_PATH_CACHE_ENTRIES {
                let oldest = guard
                    .entries
                    .iter()
                    .min_by_key(|(_, e)| e.last_used)
                    .map(|(k, _)| k.clone());
                if let Some(oldest_key) = oldest {
                    guard.entries.remove(&oldest_key);
                } else {
                    break;
                }
            }
        }
        guard.tick = guard.tick.wrapping_add(1);
        let tick = guard.tick;
        guard.entries.insert(
            key,
            ImagePathCacheEntry {
                resolved: resolved.clone(),
                last_used: tick,
            },
        );
    }

    resolved
}

/// Resolve an image URL to an absolute path on disk.
///
/// Resolution order:
/// 1. If URL is a web URL (http/https), returns None (not supported).
/// 2. If URL is an absolute path, uses it directly.
/// 3. Resolves relative to the current document's directory.
/// 4. Falls back to workspace root.
pub(super) fn resolve_image_path(
    url: &str,
    current_dir: Option<&Path>,
    workspace_root: Option<&Path>,
) -> Option<PathBuf> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }

    // Skip web URLs â€” we only support local images
    if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("data:") {
        return None;
    }

    // Strip leading file:// protocol if present and normalize MarkText-style
    // Windows separators / leading "./".
    let path_str = url.strip_prefix("file://").unwrap_or(url);
    let path_str = path_str.replace('\\', "/");
    let path_str = path_str.strip_prefix("./").unwrap_or(&path_str);

    let path = Path::new(path_str);

    // If absolute path, use directly
    if path.is_absolute() {
        if path.is_file() {
            return Some(path.to_path_buf());
        }
        return None;
    }

    // Resolve relative to current document directory
    if let Some(dir) = current_dir {
        let resolved = dir.join(path_str);
        if resolved.is_file() {
            return Some(resolved);
        }
    }

    // MarkText-style bare filename: try `<dir>/assets/<name>`.
    if let Some(name) = Path::new(path_str).file_name() {
        if let Some(dir) = current_dir {
            let resolved = dir.join("assets").join(name);
            if resolved.is_file() {
                return Some(resolved);
            }
        }
    }

    // Fall back to workspace root
    if let Some(root) = workspace_root {
        let resolved = root.join(path_str);
        if resolved.is_file() {
            return Some(resolved);
        }
        if let Some(name) = Path::new(path_str).file_name() {
            let resolved = root.join("assets").join(name);
            if resolved.is_file() {
                return Some(resolved);
            }
        }
    }

    None
}

/// Decode an image file on a background thread with size (50 MB) and
/// pixel-count (16 MP) safety limits.
pub(super) fn decode_image_on_worker(path: &Path) -> Result<(ColorImage, usize), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Failed to stat: {}", e))?;
    if meta.len() > MAX_IMAGE_FILE_BYTES {
        return Err(format!(
            "Image exceeds 50 MB limit ({:.1} MB)",
            meta.len() as f64 / (1024.0 * 1024.0)
        ));
    }

    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read: {}", e))?;
    let reader = ::image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to detect format: {}", e))?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| format!("Failed to read dimensions: {}", e))?;
    if (w as u64).saturating_mul(h as u64) > MAX_IMAGE_DECODED_PIXELS {
        return Err(format!("Image resolution {}x{} exceeds 16 MP limit", w, h));
    }

    let img = ::image::load_from_memory(&bytes).map_err(|e| format!("Failed to decode: {}", e))?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    let pixels: Vec<Color32> = rgba
        .pixels()
        .map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
        .collect();
    let byte_size = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);

    let color_image = ColorImage {
        size: [width as usize, height as usize],
        source_size: egui::vec2(width as f32, height as f32),
        pixels,
    };
    Ok((color_image, byte_size))
}

/// Render a markdown image node.
///
/// Resolves the image path relative to the current document, loads and caches
/// the texture in egui memory, and renders it scaled to fit the available width.
/// Falls back to showing alt text with a placeholder icon on failure.
pub(super) fn render_image(
    ui: &mut Ui,
    node: &MarkdownNode,
    source: &mut String,
    edit_state: &mut EditState,
    colors: &EditorColors,
    font_size: f32,
    url: &str,
    title: &str,
    width: Option<u32>,
) {
    let alt_text = node.text_content();

    // Get file context from egui memory (same context used for wikilinks)
    let wl_ctx: Option<WikilinkContext> = ui.memory(|mem| {
        mem.data
            .get_temp::<WikilinkContext>(egui::Id::new("wikilink_resolution_context"))
    });

    // Web URLs: show placeholder with link text
    if url.starts_with("http://") || url.starts_with("https://") {
        render_image_placeholder(ui, colors, font_size, &alt_text, "Web images not supported");
        return;
    }

    let resolved_path = resolve_image_path_cached(
        url,
        wl_ctx.as_ref().and_then(|c| c.current_dir.as_deref()),
        wl_ctx.as_ref().and_then(|c| c.workspace_root.as_deref()),
    );

    let Some(resolved) = resolved_path else {
        let hint = if url.is_empty() {
            "No image path"
        } else {
            "Image not found"
        };
        render_image_placeholder(ui, colors, font_size, &alt_text, hint);
        return;
    };

    let state = {
        let mut cache = global_image_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = cache.touch_or_state(&resolved) {
            existing
        } else {
            cache.set_entry(resolved.clone(), ImageCacheState::Loading, 0);
            let worker_path = resolved.clone();
            let ctx_clone = ui.ctx().clone();
            std::thread::spawn(move || {
                let res = decode_image_on_worker(&worker_path);
                if let Ok(mut cache) = global_image_cache().lock() {
                    match res {
                        Ok((image, byte_size)) => {
                            cache.set_entry(
                                worker_path,
                                ImageCacheState::Ready { image, byte_size },
                                byte_size,
                            );
                        }
                        Err(msg) => {
                            log::warn!("Failed to load image '{}': {}", worker_path.display(), msg);
                            cache.set_entry(worker_path, ImageCacheState::Failed(msg), 0);
                        }
                    }
                }
                ctx_clone.request_repaint();
            });
            ImageCacheState::Loading
        }
    };

    let cached_tex = match state {
        ImageCacheState::Loading => {
            render_image_placeholder(ui, colors, font_size, &alt_text, "Loading image...");
            return;
        }
        ImageCacheState::Ready { image, byte_size } => {
            let orig_w = image.size[0] as u32;
            let orig_h = image.size[1] as u32;
            let texture_name = format!("md_img_{}", resolved.display());
            let texture = ui
                .ctx()
                .load_texture(&texture_name, image, TextureOptions::LINEAR);
            let loaded = CachedImageTexture {
                texture,
                original_width: orig_w,
                original_height: orig_h,
            };
            if let Ok(mut cache) = global_image_cache().lock() {
                cache.set_entry(
                    resolved.clone(),
                    ImageCacheState::Loaded(loaded.clone()),
                    byte_size,
                );
            }
            loaded
        }
        ImageCacheState::Loaded(tex) => tex,
        ImageCacheState::Failed(msg) => {
            render_image_placeholder(ui, colors, font_size, &alt_text, &msg);
            return;
        }
    };

    let available_width = ui.available_width();
    let orig_w = cached_tex.original_width as f32;
    let orig_h = cached_tex.original_height as f32;

    // Explicit width (MarkText-style `<img width>`) wins; a live drag
    // preview overrides it until the pointer is released. Otherwise the
    // image fits the pane width.
    let resize_id = ui.id().with(("img_resize", node.start_line, url));
    let live_width: Option<f32> = ui.memory(|m| m.data.get_temp(resize_id));
    let max_width = available_width.max(40.0);
    let target_w = live_width
        .map(|w| w.clamp(40.0, max_width))
        .or_else(|| width.map(|w| (w as f32).min(max_width)))
        .unwrap_or_else(|| orig_w.min(max_width));
    let display_w = target_w;
    let display_h = if orig_w > 0.0 {
        orig_h * (target_w / orig_w)
    } else {
        orig_h
    };

    let sized =
        egui::load::SizedTexture::new(cached_tex.texture.id(), Vec2::new(display_w, display_h));
    let image_widget = egui::Image::from_texture(sized);
    let response = ui.add(image_widget);

    // Show tooltip with alt text and/or title on hover
    let tooltip = build_image_tooltip(&alt_text, title, url);
    if !tooltip.is_empty() {
        response.clone().on_hover_text(tooltip);
    }

    // Hover tools: copy the resolved path, reveal it in the file manager.
    // Use rect containment (not `hovered`) so the buttons stay visible
    // while the pointer is over them.
    if ui.rect_contains_pointer(response.rect) {
        let button = egui::vec2(24.0, 22.0);
        let top = response.rect.top() + 6.0;
        let right = response.rect.right() - 6.0;
        let copy_rect = egui::Rect::from_min_size(egui::pos2(right - button.x, top), button);
        let folder_rect =
            egui::Rect::from_min_size(egui::pos2(right - button.x * 2.0 - 4.0, top), button);
        let bar = egui::Rect::from_min_max(
            folder_rect.min - egui::vec2(4.0, 4.0),
            copy_rect.max + egui::vec2(4.0, 4.0),
        );
        ui.painter()
            .rect_filled(bar, 6.0, colors.code_bg.gamma_multiply(0.92));

        let copy_btn = ui.put(
            copy_rect,
            egui::Button::new(crate::ui::phosphor_icons::phosphor_rich_text(
                crate::ui::phosphor_icons::COPY,
                font_size * 0.9,
            ))
            .frame(false),
        );
        if copy_btn
            .on_hover_text(t!("image_tools.copy_path"))
            .clicked()
        {
            ui.ctx().copy_text(resolved.display().to_string());
        }

        let folder_btn = ui.put(
            folder_rect,
            egui::Button::new(crate::ui::phosphor_icons::phosphor_rich_text(
                crate::ui::phosphor_icons::FOLDER_OPEN,
                font_size * 0.9,
            ))
            .frame(false),
        );
        if folder_btn.on_hover_text(t!("image_tools.reveal")).clicked() {
            if let Some(parent) = resolved.parent() {
                if let Err(error) = open::that(parent) {
                    log::warn!("Failed to reveal image folder: {}", error);
                }
            }
        }
    }

    // Resize handle: drag the bottom-right corner to set an explicit
    // width, written back as `<img ... width="N">` (MarkText's format).
    let handle_size = 12.0;
    let handle_rect = egui::Rect::from_min_size(
        egui::pos2(
            response.rect.right() - handle_size,
            response.rect.bottom() - handle_size,
        ),
        egui::vec2(handle_size, handle_size),
    );
    let handle = ui.interact(handle_rect, resize_id.with("handle"), egui::Sense::drag());
    ui.painter()
        .rect_filled(handle_rect, 2.0, colors.link.gamma_multiply(0.85));
    if handle.hovered() || handle.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if handle.dragged() {
        if let Some(pos) = ui.ctx().pointer_latest_pos() {
            let new_w = (pos.x - response.rect.left()).clamp(40.0, max_width);
            ui.memory_mut(|m| m.data.insert_temp(resize_id, new_w));
            ui.ctx().request_repaint();
        }
    }
    if handle.drag_stopped() {
        let final_w = ui
            .memory(|m| m.data.get_temp::<f32>(resize_id))
            .unwrap_or(target_w)
            .round()
            .max(40.0) as u32;
        ui.memory_mut(|m| m.data.remove::<f32>(resize_id));
        if commit_image_resize(ui.ctx(), source, edit_state, node, url, &alt_text, final_w) {
            ui.ctx().request_repaint();
        }
    }
}

pub(super) fn commit_image_resize(
    ctx: &egui::Context,
    source: &mut String,
    edit_state: &mut EditState,
    node: &MarkdownNode,
    url: &str,
    alt_text: &str,
    width: u32,
) -> bool {
    let mut resized = false;
    rendered_commit_undo::record_source_commit(ctx, source, |source| {
        resized = write_image_width(source, node, url, alt_text, width);
    });
    if resized {
        mark_line_modified(edit_state, node.start_line);
    }
    resized
}

/// Write an explicit pixel width back to the source as an HTML `<img>` tag,
/// replacing the markdown image or the existing `<img ...>` tag on that line.
pub(super) fn write_image_width(
    source: &mut String,
    node: &MarkdownNode,
    url: &str,
    alt: &str,
    width: u32,
) -> bool {
    let eol = crate::state::LineEnding::detect(source).as_str();
    let trailing = if source.ends_with('\n') { eol } else { "" };
    let mut lines: Vec<String> = source.lines().map(|line| line.to_string()).collect();
    if node.start_line == 0 || node.start_line > lines.len() {
        return false;
    }
    let start = node.start_line - 1;
    let end = node.end_line.saturating_sub(1).min(lines.len() - 1);
    let markdown_form = format!("![{alt}]({url})");
    let replacement = format!(
        "<img src=\"{}\" alt=\"{}\" width=\"{}\" />",
        url.replace('"', "&quot;"),
        alt.replace('"', "&quot;"),
        width
    );

    for line in start..=end {
        if let Some(pos) = lines[line].find(&markdown_form) {
            lines[line] = format!(
                "{}{}{}",
                &lines[line][..pos],
                replacement,
                &lines[line][pos + markdown_form.len()..]
            );
            *source = format!("{}{}", lines.join(eol), trailing);
            return true;
        }
        if let Some(open) = lines[line].find("<img") {
            if let Some(close_rel) = lines[line][open..].find('>') {
                let close = open + close_rel + 1;
                lines[line] = format!(
                    "{}{}{}",
                    &lines[line][..open],
                    replacement,
                    &lines[line][close..]
                );
                *source = format!("{}{}", lines.join(eol), trailing);
                return true;
            }
        }
    }
    false
}

/// Build a tooltip string from alt text, title, and URL.
pub(super) fn build_image_tooltip(alt_text: &str, title: &str, url: &str) -> String {
    let mut parts = Vec::new();
    if !alt_text.is_empty() {
        parts.push(alt_text.to_string());
    }
    if !title.is_empty() && title != alt_text {
        parts.push(title.to_string());
    }
    if !url.is_empty() {
        parts.push(url.to_string());
    }
    parts.join("\n")
}

/// Render a placeholder for images that couldn't be loaded.
/// Shows an icon and the alt text (or an error hint).
pub(super) fn render_image_placeholder(
    ui: &mut Ui,
    colors: &EditorColors,
    font_size: f32,
    alt_text: &str,
    hint: &str,
) {
    let frame_color = colors.quote_border;
    let bg_color = colors.code_bg;

    egui::Frame::new()
        .fill(bg_color)
        .stroke(egui::Stroke::new(1.0, frame_color))
        .corner_radius(4)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Image icon
                ui.label(
                    RichText::new("\u{1F5BC}") // ðŸ–¼ framed picture emoji
                        .color(frame_color)
                        .size(font_size * 1.2),
                );

                ui.vertical(|ui| {
                    if !alt_text.is_empty() {
                        ui.label(
                            RichText::new(alt_text)
                                .color(colors.text)
                                .size(font_size)
                                .italics(),
                        );
                    }
                    ui.label(
                        RichText::new(hint)
                            .color(frame_color)
                            .size(font_size * 0.85),
                    );
                });
            });
        });
}
