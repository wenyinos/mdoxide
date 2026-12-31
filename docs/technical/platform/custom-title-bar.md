# Custom Title Bar

## Overview

MDOxide uses a custom title bar instead of native OS window decorations. This provides a consistent look across Windows and Linux (macOS is not supported), and follows MarkText's frameless chrome.

## Key Files

- `src/app/title_bar.rs` - Title bar rendering (`render_title_bar`) and hamburger application menu
- `src/app/mod.rs` - `render_ui()` calls `render_title_bar()` unless the Linux OS title bar option is enabled
- `src/main.rs` - Window configuration with `with_decorations(use_system_title_bar)`

## Implementation Details

### Window Configuration

The window is created without native decorations:

```rust
let mut viewport = eframe::egui::ViewportBuilder::default()
    .with_title(APP_NAME)
    .with_decorations(use_system_title_bar) // false = custom title bar
    .with_inner_size([width, height])
    .with_min_inner_size([400.0, 300.0]);
```

### Title Bar Structure

The title bar is a single 32px row (`egui::Panel::top("title_bar")`) containing MarkText-style controls:

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ ☰   tab title / path …   words · chars   R S V   ⚡ ⚙                  _ □ × │
└──────────────────────────────────────────────────────────────────────────────┘
```

### Components

| Element | Description |
|---------|-------------|
| Hamburger menu | `☰` opens the application menu (File / Edit / View / Format / Tools / Help actions) |
| Document title & path | Tab title with unsaved dot, centred parent path, word/character count |
| View switch | `R` / `S` / `V` segmented control (Raw / Split / Rendered) |
| Shortcuts | Focus-mode and settings quick buttons |
| Window controls | Minimize, maximize/restore, close (red hover), hidden when maximized/zen as appropriate |

### Theme Integration

The bar uses the active theme's panel background and accent:

```rust
let title_bar_color = ctx.global_style().visuals.panel_fill;
let accent = self.state.settings.mdoxide_accent_rgb();
let close_hover_color = egui::Color32::from_rgb(232, 17, 35); // Windows-style red
```

### Window Controls

#### Drag to Move

```rust
let drag_response = ui.allocate_rect(drag_rect, Sense::click_and_drag());
if drag_response.dragged() {
    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
}
```

#### Double-Click to Maximize

```rust
if drag_response.double_clicked() {
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
}
```

### Window State Tracking

The app tracks window position and size for persistence:

```rust
fn update_window_state(&mut self, ctx: &Context) -> bool {
    ctx.input(|i| {
        if let Some(rect) = i.viewport().outer_rect {
            // Update settings.window_size with current position/size
        }
    });
}
```

## Dynamic Window Title

The title updates based on the active tab:

```rust
fn window_title(&self) -> String {
    if let Some(tab) = self.state.active_tab() {
        format!("{} - {}", tab.title(), APP_NAME)
    } else {
        APP_NAME.to_string()
    }
}
```

Updated via viewport command each frame:

```rust
ctx.send_viewport_cmd(ViewportCommand::Title(title));
```

## Close Request Handling

Close button triggers unsaved changes check:

```rust
if close_btn.clicked() {
    if self.state.request_exit() {
        self.should_exit = true;
    }
    // Otherwise confirmation dialog is shown
}
```

## Related Documentation

- [eframe Window](./eframe-window.md) - Window lifecycle and configuration
- [Command Palette](../ui/command-palette.md) - Hamburger-adjacent quick command launcher
