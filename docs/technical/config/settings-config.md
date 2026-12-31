# Settings & Configuration

## Overview

User preferences and application settings system with JSON serialization, validation, and sanitization for MDOxide.

## Key Files

- `src/config/mod.rs` - Config module declaration
- `src/config/settings/mod.rs` + `appearance.rs` + `shortcuts.rs` - Settings struct, enums, validation

## Implementation Details

### Settings Struct

The `Settings` struct contains all user-configurable options:

```rust
pub struct Settings {
    // Appearance
    pub theme: Theme,              // Light, Dark, System, DuskfoxBlurred
    pub accent_color: [u8; 3],     // MDOxide UI accent RGB; see `src/theme/mod.rs`
    pub view_mode: ViewMode,       // Raw, Rendered, Split
    pub default_view_mode: ViewMode,
    pub max_line_width: MaxLineWidth, // Auto (default) / Off / Col80 / Col100 / Col120 / Custom
    pub ui_zoom: f32,               // 1.0 = 100%
    pub show_line_numbers: bool,
    pub font_size: f32,
    pub font_family: EditorFont,   // Inter, JetBrainsMono (see `src/fonts/`)
    
    // Editor Behavior
    pub word_wrap: bool,
    pub tab_size: u8,
    pub use_spaces: bool,
    pub auto_save_enabled_default: bool,
    pub auto_save_delay_ms: u32,           // idle delay, not interval
    
    // Session & History
    pub recent_files: Vec<PathBuf>,
    pub max_recent_files: usize,
    pub last_open_tabs: Vec<TabInfo>,
    pub active_tab_index: usize,
    
    // Window State
    pub window_size: WindowSize,
    pub split_ratio: f32,
    
    // Syntax Highlighting
    pub syntax_theme: String,
}
```

### Supporting Types

| Type | Purpose |
|------|---------|
| `Theme` | Color theme enum (Light, Dark, System, DuskfoxBlurred / `duskfox-blurred`) |
| `accent_color` | RGB triplet for user **MDOxide accent** (headings, selection tint, primary chrome). Use `mdoxide_accent_rgb()` for `Color32`. Markdown **links** are not tinted by this. Default `#409EFF`, defined in `src/theme/accent.rs`. |
| `ViewMode` | Editor layout enum: `Raw`, `Rendered`, `Split` (serde lowercase) |
| `EditorFont` | Font selection enum: `Inter`, `JetBrainsMono`, `Custom(String)` (serde lowercase; custom uses `"custom"`) |
| `WindowSize` | Window dimensions and position |
| `TabInfo` | Open tab state for session restoration |

### Serialization

All types derive `Serialize` and `Deserialize` with serde attributes:

- `#[serde(default)]` - Use defaults for missing fields
- `#[serde(rename_all = "lowercase")]` - Consistent JSON keys
- `#[serde(skip_serializing_if = "Option::is_none")]` - Omit None values

### Validation

```rust
impl Settings {
    // Validation constraints
    pub const MIN_FONT_SIZE: f32 = 8.0;
    pub const MAX_FONT_SIZE: f32 = 72.0;
    pub const MIN_TAB_SIZE: u8 = 1;
    pub const MAX_TAB_SIZE: u8 = 8;
    
    /// Returns list of validation errors
    pub fn validate(&self) -> Vec<ValidationError> { ... }
    
    /// Check if settings are valid
    pub fn is_valid(&self) -> bool { ... }
    
    /// Clamp values to valid ranges
    pub fn sanitize(&mut self) { ... }
    
    /// Load and sanitize in one step
    pub fn from_json_sanitized(json: &str) -> Result<Self, serde_json::Error> { ... }
}
```

### Validated Fields

| Field | Constraint |
|-------|------------|
| `font_size` | 8.0 - 72.0 |
| `tab_size` | 1 - 8 |
| `window_size.width/height` | 200.0 - 10000.0 |
| `split_ratio` | 0.0 - 1.0 |
| `ui_zoom` | 0.2 - 5.0 |
| `auto_save_delay_ms` | 5000 - 300000 |
| `max_line_width` (Custom) | 400 - 2000 px |
| `max_recent_files` | 1 - 100 |
| `auto_save_delay_ms` | 5000 - 300000 |

## Dependencies Used

- `serde` (1.x) - Serialization framework
- `serde_json` (1.x) - JSON support

## Usage

```rust
use crate::config::{Settings, Theme, ViewMode};

// Create with defaults
let settings = Settings::default();

// Load from JSON with sanitization
let settings = Settings::from_json_sanitized(json_str)?;

// Add recent file
settings.add_recent_file(PathBuf::from("/path/to/file.md"));

// Validate before saving
if !settings.is_valid() {
    settings.sanitize();
}
```

### JSON Example

```json
{
  "theme": "dark",
  "view_mode": "splitview",
  "show_line_numbers": true,
  "font_size": 14.0,
  "font_family": "inter",
  "word_wrap": true,
  "tab_size": 4,
  "recent_files": ["/path/to/file.md"],
  "window_size": {
    "width": 1200.0,
    "height": 800.0
  },
  "split_ratio": 0.5
}
```

Note: `font_family` accepts `"inter"` or `"jetbrainsmono"` (lowercase).

## Tests

Run settings tests:

```bash
cargo test config::settings::tests
```

**27 tests** covering:
- Default values
- Serialization roundtrip
- Missing field defaults
- Validation constraints
- Sanitization behavior
- Recent files management
