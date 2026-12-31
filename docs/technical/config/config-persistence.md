# Configuration Persistence

## Overview

The configuration persistence module handles loading and saving application settings to platform-specific directories with robust error handling and graceful fallback to defaults.

## Key Files

- `src/config/persistence.rs` - Core persistence functions
- `src/config/mod.rs` - Module exports
- `src/config/settings/mod.rs` + `appearance.rs` + `shortcuts.rs` - Settings struct being persisted

## Implementation Details

### Platform-Specific Directories

The module uses the `dirs` crate to determine the appropriate config directory for each platform:

| Platform | Config Directory |
|----------|------------------|
| Windows | `%APPDATA%\mdoxide\` |
| macOS | `~/Library/Application Support/mdoxide/` |
| Linux | `~/.config/mdoxide/` |

`MDOXIDE_DATA_DIR` overrides this location for portable setups, and a `portable/` folder next to the executable enables portable mode.

Configuration is stored in `config.json` within this directory.

### Test Isolation

In test builds (`#[cfg(test)]`), `get_config_dir()` resolves to a per-process temporary directory (`<temp>/mdoxide-test-config-<pid>`) and skips portable-mode detection. Tests create `AppState` with default settings and may call `open_file_with_focus()` / `save_config_silent()`; isolation guarantees running `cargo test` never reads or overwrites the developer's real user configuration.

### Public API

```rust
// Load config (graceful fallback to defaults)
pub fn load_config() -> Settings

// Load config with full error information
pub fn load_config_strict() -> Result<Settings>

// Save config (atomic write)
pub fn save_config(settings: &Settings) -> Result<()>

// Save config, ignoring errors (returns bool)
pub fn save_config_silent(settings: &Settings) -> bool

// Load or create default config
pub fn load_or_create_config() -> Settings

// Utility functions
pub fn get_config_dir() -> Result<PathBuf>
pub fn get_config_file_path() -> Result<PathBuf>
pub fn config_exists() -> bool
pub fn delete_config() -> Result<()>
```

### Error Handling Strategy

The module uses a multi-level approach:

1. **`load_config()`** - Always returns valid `Settings`, falling back to defaults on any error
2. **`load_config_strict()`** - Returns `Result<Settings>` for explicit error handling
3. **`save_config_silent()`** - Best-effort save for non-critical scenarios (e.g., on exit)

### Graceful Fallback Scenarios

| Scenario | Behavior |
|----------|----------|
| Config file missing | Return defaults |
| Config file empty | Return defaults |
| Invalid JSON | Log warning, return defaults |
| Invalid values | Sanitize to valid ranges |
| Write permission denied | Log error, return false |

### Atomic Writes

The `save_config()` function uses a durable atomic write pattern:

1. Serialize the new settings and compare with the existing `config.json`; if identical, skip the write (prevents repeated saves from overwriting `config.json.bak` with the same content)
2. Copy the previous `config.json` to `config.json.bak` (atomically)
3. Atomically replace `config.json` (temp file + fsync + rename + directory fsync)

This prevents data corruption if the app crashes during write and preserves the last real previous version in `config.json.bak`.

## Session Restoration (Tab Persistence)

The configuration system includes support for restoring open tabs between sessions.

### Tab Info Structure

Each open tab's state is serialized to `TabInfo`:

```rust
pub struct TabInfo {
    pub path: Option<PathBuf>,       // File path (None for unsaved)
    pub modified: bool,              // Had unsaved changes
    pub cursor_position: (usize, usize), // (line, column)
    pub scroll_offset: f32,          // Scroll position
    pub view_mode: ViewMode,         // Raw / Rendered / Split
    pub split_ratio: f32,            // Left pane ratio, default 0.5
}
```

### Session Data in Settings

```rust
pub struct Settings {
    // ... other fields ...
    pub last_open_tabs: Vec<TabInfo>,  // Persisted per-path tab metadata (LRU cap 100)
    pub active_tab_index: usize,       // Legacy index, clamped on sanitize
}
```

> **Note:** Full session tabs/content live in `session.json` / `session.recovery.json` + `recovery/` (see [`../files/session-persistence.md`](../files/session-persistence.md)). `last_open_tabs` is also used as a per-path metadata store (view mode, split ratio) via `Settings::tab_info_for_path` / `upsert_tab_info`, capped at `MAX_LAST_OPEN_TABS = 100`.

### Persistence Flow

**On Application Exit:**
1. `AppState::shutdown()` is called
2. Session state is captured to `session.json` by the session module
3. Settings (including `last_open_tabs` metadata and `active_tab_index`) are written via `save_config_silent()`
4. Recovery snapshots are retained/cleared per the clean-shutdown rules

**On Application Startup:**
1. `AppState::new()` loads settings via `load_config()`
2. Session restoration is driven by `session.json` / `session.recovery.json` (see [`../files/session-persistence.md`](../files/session-persistence.md)); `last_open_tabs` supplies per-path view-mode/split-ratio metadata via `tab_info_for_path`
3. Missing/unreadable files are skipped with a warning; unsaved tabs without a path are not restored from `last_open_tabs`
4. `active_tab_index` is clamped to a valid range
5. If no tabs are restored, the app creates an empty tab (or shows Welcome when `show_welcome_on_empty_launch` is on)

### Error Handling

| Scenario | Behavior |
|----------|----------|
| File no longer exists | Skip tab, log warning |
| File read error | Skip tab, log warning |
| Unsaved tab (no path) | Skip tab |
| Invalid active_tab_index | Clamp to valid range |
| All tabs fail to restore | Create empty tab |

### Conversion Functions

```rust
// Tab to TabInfo (for persistence)
impl Tab {
    pub fn to_tab_info(&self) -> TabInfo { ... }
}

// TabInfo to Tab (for restoration)
impl Tab {
    pub fn from_tab_info(id, info: &TabInfo, content: String) -> Self { ... }
}
```

## Window State Persistence

The configuration system persists window size, position, and maximize state.

### WindowSize Structure

```rust
pub struct WindowSize {
    pub width: f32,
    pub height: f32,
    pub x: Option<f32>,      // Position (optional)
    pub y: Option<f32>,
    pub maximized: bool,
}
```

### Dirty Flag Mechanism

Settings are only saved when modified. The `AppState` tracks changes via a `settings_dirty` flag:

```rust
// Mark settings as needing save
state.mark_settings_dirty();

// Save if dirty (called periodically and on shutdown)
state.save_settings_if_dirty();
```

### Window State Update Flow

1. `update_window_state()` is called every frame in `src/app/mod.rs`
2. Detects size/position changes (threshold: 1.0 pixel)
3. Updates `settings.window_size` with current values
4. Calls `mark_settings_dirty()` to trigger eventual save

**Key:** The dirty flag must be set when window state changes, otherwise settings won't be persisted (fixed in v0.2.5 - GitHub Issue #15).

### Startup Restoration

On startup (`main.rs`), window state is applied:

```rust
// Apply size
viewport.with_inner_size([window_size.width, window_size.height])

// Apply position if saved
if let (Some(x), Some(y)) = (window_size.x, window_size.y) {
    viewport.with_position([x, y])
}

// Apply maximized state
if window_size.maximized {
    viewport.with_maximized(true)
}
```

## Dependencies Used

- `dirs` (5.x) - Platform-specific directory resolution
- `serde_json` (1.x) - JSON serialization/deserialization
- `log` (0.4) - Logging warnings and errors

## Usage

```rust
use crate::config::{load_config, save_config, Settings};

// On app startup
let settings = load_config(); // Always succeeds

// After user changes settings
settings.theme = Theme::Dark;
if let Err(e) = save_config(&settings) {
    eprintln!("Warning: Could not save settings: {}", e);
}

// On app exit (best effort)
save_config_silent(&settings);
```

## Tests

Run tests with:

```bash
cargo test config::persistence
```

Test coverage includes:
- Platform directory resolution
- Valid/invalid JSON loading
- Partial config (missing fields use defaults)
- Corrupted config fallback
- Save/load roundtrip
- Unknown fields ignored
- Value sanitization

**Session restoration tests** (in `src/state/mod.rs`):
- `test_tab_from_tab_info` - TabInfo to Tab conversion
- `test_restore_session_tabs_empty_settings` - No tabs to restore
- `test_restore_session_tabs_with_missing_file` - Graceful handling
- `test_restore_session_tabs_skips_unsaved` - Unsaved tabs skipped
- `test_restore_session_tabs_active_index_clamped` - Index validation
- `test_restore_session_tabs_with_temp_file` - Full restoration
- `test_restore_multiple_tabs_with_temp_files` - Multiple tabs
- `test_restore_partial_tabs_missing_file` - Partial restoration

The module uses `tempfile` for isolated filesystem tests.
