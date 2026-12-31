# eframe Window System

## Overview

The main application window implementation using eframe/egui. Handles window lifecycle, dynamic title updates, responsive layout, and window state persistence.

## Key Files

- `src/app/mod.rs` - Main `MDOxideApp` struct implementing `eframe::App`
- `src/main.rs` - Application entry point with `eframe::run_native`

## Implementation Details

### MDOxideApp Structure

```rust
pub struct MDOxideApp {
    state: AppState,              // Central application state
    should_exit: bool,            // Exit flag after confirmation
    last_window_size: Option<egui::Vec2>,  // For detecting changes
    last_window_pos: Option<egui::Pos2>,   // For detecting changes
}
```

### Entry Point Configuration

The application is launched via `eframe::run_native()` with `NativeOptions`:

```rust
let mut viewport = eframe::egui::ViewportBuilder::default()
    .with_title(APP_NAME)
    .with_decorations(use_system_title_bar) // custom chrome by default; Linux can opt into OS title bar
    .with_inner_size([window_size.width, window_size.height])
    .with_min_inner_size([400.0, 300.0]);
// .with_position([x, y]) when saved; .with_maximized(true) when saved maximized
```

### Dynamic Window Title

The window title updates reactively based on the active tab:

| State | Title Format |
|-------|-------------|
| New file | `Untitled - MDOxide` |
| Saved file | `filename.md - MDOxide` |
| Modified | `filename.md* - MDOxide` |

Implementation uses `ViewportCommand::Title`:
```rust
ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
```

### Window State Persistence

Window size and position are tracked and saved to settings:

1. `update_window_state()` monitors viewport changes
2. Changes detected via `outer_rect` from viewport info
3. Settings updated with new `WindowSize` values
4. Saved on application shutdown via `AppState::shutdown()`

### Close Request Handling

The app intercepts close requests to check for unsaved changes:

```rust
if ctx.input(|i| i.viewport().close_requested()) {
    if !self.handle_close_request() {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    }
}
```

### UI Layout

| Panel | Purpose |
|-------|---------|
| `egui::Panel::top("title_bar")` | MarkText-style 32px title bar with hamburger menu, view-mode R/S/V switch, focus/settings shortcuts, centred path and window controls (hidden when the Linux OS title bar option is enabled) |
| Tab strip | 28px tab bar rendered above the central editor (`src/app/central/tab_bar.rs`) |
| `CentralPanel` | Main content area (editor / viewers) |

There is no bottom status bar in the current UI; word/character counts sit in the title bar.

### Dialog Windows

- **Confirmation Dialog**: Unsaved changes on exit/close
- **About / Settings / Welcome special tabs** (`SpecialTabKind`) instead of modal dialogs

## Dependencies Used

- `eframe` - Native application framework
- `egui` - Immediate mode GUI library
- `log` - Logging for debug/info messages

## Usage

Run the application:
```bash
cargo run
```

The window will:
1. Load size/position from settings (or use defaults: 1200x800)
2. Display with 32px title bar (hamburger menu + controls) and tab strip
3. Track and save window state changes
4. Show confirmation dialog on exit if unsaved changes exist

## Tests

This module uses manual testing:

1. **Window sizing**: Resize window → close → reopen → verify size restored
2. **Position persistence**: Move window → close → reopen → verify position
3. **Title updates**: Create tabs, modify content → verify title changes
4. **Exit handling**: Modify tab → try to close → verify confirmation dialog
5. **Menu actions**: hamburger menu → New / Open / Save / Exit

## Related Documentation

- [App State](../app-state.md) - AppState integration
- [Settings & Config](../config/settings-config.md) - WindowSize struct
