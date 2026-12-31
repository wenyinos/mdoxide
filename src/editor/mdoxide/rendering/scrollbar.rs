//! Custom scrollbar rendering and interaction for `MDOxideEditor`.

use egui::Sense;

/// Renders a scrollbar using egui's animation system for consistent behavior.
///
/// This matches the style and behavior of egui's built-in ScrollArea scrollbars:
/// - Thin when idle (4px), expands on hover (8px)
/// - Smooth fade in/out animations
/// - Fades out completely when mouse leaves the editor area
/// - Proper colors from theme
#[allow(clippy::too_many_arguments)]
pub(in crate::editor::mdoxide) fn render_scrollbar<F>(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id: egui::Id,
    rect: egui::Rect,
    vertical: bool,
    content_offset: f32, // gutter width for horizontal scrollbar
    viewport_size: f32,
    content_size: f32,
    current_scroll: f32,
    mouse_over_editor: bool,
    mut on_scroll: F,
) where
    F: FnMut(f32),
{
    // Scrollbar dimensions - match egui defaults
    const WIDTH_NARROW: f32 = 4.0;
    const WIDTH_WIDE: f32 = 8.0;
    const INTERACT_WIDTH: f32 = 12.0;
    const MIN_THUMB_SIZE: f32 = 20.0;
    const MARGIN: f32 = 2.0;

    // Calculate interaction rectangle (larger area for easier grabbing)
    let interact_rect = if vertical {
        egui::Rect::from_min_size(
            egui::pos2(rect.max.x - INTERACT_WIDTH, rect.min.y + MARGIN),
            egui::vec2(INTERACT_WIDTH, rect.height() - MARGIN * 2.0),
        )
    } else {
        egui::Rect::from_min_size(
            egui::pos2(
                rect.min.x + content_offset + MARGIN,
                rect.max.y - INTERACT_WIDTH,
            ),
            egui::vec2(viewport_size - MARGIN * 2.0, INTERACT_WIDTH),
        )
    };

    // Check direct scrollbar interaction
    let response = ui.interact(interact_rect, id, Sense::click_and_drag());
    let scrollbar_hovered = response.hovered();
    let scrollbar_dragged = response.dragged();

    // Scrollbar visibility: show when mouse is over editor area OR being dragged
    let should_show = mouse_over_editor || scrollbar_dragged;

    // Use egui's animation for smooth fade in/out (like ScrollArea does)
    // Fade in fast (0.1s), fade out slower (0.2s)
    let fade_time = if should_show { 0.1 } else { 0.2 };
    let visibility_anim =
        ui.ctx()
            .animate_bool_with_time(id.with("visible"), should_show, fade_time);

    // Don't render at all if completely faded out
    if visibility_anim <= 0.001 {
        return;
    }

    // Width animation: expand when directly hovering the scrollbar
    let width_anim = ui.ctx().animate_bool_with_time(
        id.with("hover"),
        scrollbar_hovered || scrollbar_dragged,
        0.1,
    );
    let visual_width = egui::lerp(WIDTH_NARROW..=WIDTH_WIDE, width_anim);

    // Calculate visual rectangle based on animated width
    let visual_rect = if vertical {
        egui::Rect::from_min_size(
            egui::pos2(rect.max.x - visual_width - MARGIN, rect.min.y + MARGIN),
            egui::vec2(visual_width, rect.height() - MARGIN * 2.0),
        )
    } else {
        egui::Rect::from_min_size(
            egui::pos2(
                rect.min.x + content_offset + MARGIN,
                rect.max.y - visual_width - MARGIN,
            ),
            egui::vec2(viewport_size - MARGIN * 2.0, visual_width),
        )
    };

    // Calculate thumb position and size
    let visible_ratio = if content_size > 0.0 {
        (viewport_size / content_size).min(1.0)
    } else {
        1.0
    };
    let track_length = if vertical {
        visual_rect.height()
    } else {
        visual_rect.width()
    };
    let thumb_size = (track_length * visible_ratio).max(MIN_THUMB_SIZE);

    let max_scroll = (content_size - viewport_size).max(0.0);
    let scroll_ratio = if max_scroll > 0.0 {
        (current_scroll / max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let thumb_travel = (track_length - thumb_size).max(0.0);
    let thumb_offset = thumb_travel * scroll_ratio;

    let thumb_rect = if vertical {
        egui::Rect::from_min_size(
            egui::pos2(visual_rect.min.x, visual_rect.min.y + thumb_offset),
            egui::vec2(visual_width, thumb_size),
        )
    } else {
        egui::Rect::from_min_size(
            egui::pos2(visual_rect.min.x + thumb_offset, visual_rect.min.y),
            egui::vec2(thumb_size, visual_width),
        )
    };

    // Handle scrollbar interaction
    if scrollbar_dragged && thumb_travel > 0.0 {
        if let Some(pointer_pos) = ui.input(|i| i.pointer.hover_pos()) {
            let relative = if vertical {
                pointer_pos.y - interact_rect.min.y - thumb_size / 2.0
            } else {
                pointer_pos.x - interact_rect.min.x - thumb_size / 2.0
            };
            let drag_ratio = (relative / thumb_travel).clamp(0.0, 1.0);
            on_scroll(drag_ratio * max_scroll);
        }
    }

    // Handle click on track (jump to position)
    if response.clicked()
        && thumb_travel > 0.0
        && !thumb_rect.contains(response.interact_pointer_pos().unwrap_or_default())
    {
        if let Some(pointer_pos) = response.interact_pointer_pos() {
            let relative = if vertical {
                pointer_pos.y - interact_rect.min.y - thumb_size / 2.0
            } else {
                pointer_pos.x - interact_rect.min.x - thumb_size / 2.0
            };
            let click_ratio = (relative / thumb_travel).clamp(0.0, 1.0);
            on_scroll(click_ratio * max_scroll);
        }
    }

    // Determine thumb color based on interaction state
    // Base alpha: higher when dragged/hovered, lower when just visible
    let base_alpha = if scrollbar_dragged {
        200.0
    } else if scrollbar_hovered {
        160.0
    } else {
        100.0
    };

    // Apply visibility animation for fade in/out
    let alpha = (base_alpha * visibility_anim) as u8;

    let thumb_color = if ui.visuals().dark_mode {
        egui::Color32::from_white_alpha(alpha)
    } else {
        egui::Color32::from_black_alpha(alpha)
    };

    // Draw the scrollbar thumb with rounded corners
    painter.rect_filled(thumb_rect, visual_width / 2.0, thumb_color);
}
