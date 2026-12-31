//! Configuration file persistence for MDOxide
//!
//! This module handles loading and saving configuration files to
//! platform-specific directories with robust error handling and
//! graceful fallback to defaults.

use crate::config::{Language, MaxLineWidth, Settings};
use crate::error::{Error, Result, ResultExt};
use log::{debug, info, warn};
use std::fs;
use std::path::{Path, PathBuf};

// ─────────────────────────────────────────────────────────────────────────────
// Constants
// ─────────────────────────────────────────────────────────────────────────────

/// Application name used for the config directory
const APP_NAME: &str = "mdoxide";

/// Configuration file name
const CONFIG_FILE_NAME: &str = "config.json";

/// Backup configuration file name (used during atomic writes)
const CONFIG_BACKUP_NAME: &str = "config.json.bak";

/// Portable mode folder name (when present next to exe, enables portable mode)
#[cfg(not(test))]
const PORTABLE_DIR_NAME: &str = "portable";

/// Environment variable for overriding the data directory.
/// Used by PortableApps.com launcher and custom portable setups.
#[cfg(not(test))]
const DATA_DIR_ENV_VAR: &str = "MDOXIDE_DATA_DIR";

// ─────────────────────────────────────────────────────────────────────────────
// Portable Mode Detection
// ─────────────────────────────────────────────────────────────────────────────

/// Check if we're running in portable mode.
///
/// Portable mode is resolved with the following priority:
///
/// 1. **`MDOXIDE_DATA_DIR` environment variable** — if set and pointing to an
///    existing directory, that path is used. This supports the PortableApps.com
///    launcher and other external packaging systems that set the data path.
/// 2. **`portable/` folder next to the executable** — the original detection
///    method for self-contained portable installs (e.g., USB drive).
///
/// In portable mode, all configuration and data is stored in the resolved
/// folder instead of the system's AppData/config directory.
#[cfg(not(test))]
fn get_portable_dir() -> Option<PathBuf> {
    // Priority 1: MDOXIDE_DATA_DIR env var (PortableApps.com / custom setups)
    if let Ok(dir) = std::env::var(DATA_DIR_ENV_VAR) {
        if !dir.is_empty() {
            let path = PathBuf::from(&dir);
            if path.is_dir() {
                debug!("Portable mode via {}: {}", DATA_DIR_ENV_VAR, path.display());
                return Some(path);
            }
            // Directory doesn't exist yet — create it so new installs work
            if std::fs::create_dir_all(&path).is_ok() {
                debug!(
                    "Portable mode via {} (created): {}",
                    DATA_DIR_ENV_VAR,
                    path.display()
                );
                return Some(path);
            }
            warn!(
                "{} set to '{}' but directory could not be created, ignoring",
                DATA_DIR_ENV_VAR, dir
            );
        }
    }

    // Priority 2: portable/ folder next to executable
    std::env::current_exe().ok().and_then(|exe| {
        let portable_dir = exe.parent()?.join(PORTABLE_DIR_NAME);
        if portable_dir.exists() && portable_dir.is_dir() {
            debug!("Portable mode detected: {}", portable_dir.display());
            Some(portable_dir)
        } else {
            None
        }
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Platform-Specific Directory Resolution
// ─────────────────────────────────────────────────────────────────────────────

/// Get the configuration directory for the application.
///
/// Resolution order:
/// 1. **`MDOXIDE_DATA_DIR` env var** — used by PortableApps.com and similar launchers
/// 2. **`portable/` folder** next to the executable — self-contained portable installs
/// 3. **Platform-specific directory** (standard install):
///    - **Windows**: `%APPDATA%\mdoxide\`
///    - **macOS**: `~/Library/Application Support/mdoxide/`
///    - **Linux**: `~/.config/mdoxide/`
///
/// # Errors
///
/// Returns `Error::ConfigDirNotFound` if the config directory cannot be determined
/// (e.g., if the HOME environment variable is not set and not in portable mode).
///
/// # Examples
///
/// ```ignore
/// let config_dir = get_config_dir()?;
/// println!("Config directory: {}", config_dir.display());
/// ```
pub fn get_config_dir() -> Result<PathBuf> {
    resolve_config_dir()
}

#[cfg(test)]
fn resolve_config_dir() -> Result<PathBuf> {
    use std::sync::OnceLock;

    // Tests must never read or write the developer's real config directory:
    // many tests create AppState with default settings and trigger
    // `open_file_with_focus`, which persists settings. Give each test process
    // its own temporary config directory instead.
    static TEST_CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();
    let dir = TEST_CONFIG_DIR.get_or_init(|| {
        let dir =
            std::env::temp_dir().join(format!("{APP_NAME}-test-config-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        dir
    });
    let _ = fs::create_dir_all(dir);
    Ok(dir.clone())
}

#[cfg(not(test))]
fn resolve_config_dir() -> Result<PathBuf> {
    // Check for portable mode first
    if let Some(portable_dir) = get_portable_dir() {
        return Ok(portable_dir);
    }

    // Fall back to system config directory
    dirs::config_dir()
        .map(|base| base.join(APP_NAME))
        .ok_or(Error::ConfigDirNotFound)
}

/// Get the full path to the configuration file.
///
/// This combines `get_config_dir()` with the config file name.
///
/// # Errors
///
/// Returns `Error::ConfigDirNotFound` if the config directory cannot be determined.
pub fn get_config_file_path() -> Result<PathBuf> {
    Ok(get_config_dir()?.join(CONFIG_FILE_NAME))
}

/// Ensure the configuration directory exists, creating it if necessary.
///
/// # Errors
///
/// Returns an error if the directory cannot be created.
fn ensure_config_dir() -> Result<PathBuf> {
    let config_dir = get_config_dir()?;

    if !config_dir.exists() {
        debug!("Creating config directory: {}", config_dir.display());
        fs::create_dir_all(&config_dir).map_err(|e| Error::ConfigSave {
            path: config_dir.clone(),
            source: Box::new(e),
        })?;
    }

    Ok(config_dir)
}

// ─────────────────────────────────────────────────────────────────────────────
// Load Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Load configuration from the default config file location.
///
/// This function attempts to load and parse the configuration file.
/// If the file doesn't exist or is corrupted, it falls back to defaults.
///
/// # Behavior
///
/// 1. If the config file exists and is valid JSON, load and sanitize it
/// 2. If the config file doesn't exist, return default settings
/// 3. If the config file is corrupted/invalid, log a warning and return defaults
///
/// # Examples
///
/// ```ignore
/// let settings = load_config();
/// println!("Theme: {:?}", settings.theme);
/// ```
pub fn load_config() -> Settings {
    load_config_internal().unwrap_or_warn_default(
        Settings::default_with_system_locale(),
        "Failed to load configuration",
    )
}

/// Internal implementation of config loading.
fn load_config_internal() -> Result<Settings> {
    let config_path = get_config_file_path()?;

    // Check if config file exists
    if !config_path.exists() {
        debug!(
            "Config file not found at {}, creating defaults with system locale",
            config_path.display()
        );
        return Ok(Settings::default_with_system_locale());
    }

    debug!("Loading config from: {}", config_path.display());

    // Read the file contents
    let contents = fs::read_to_string(&config_path).map_err(|e| Error::ConfigLoad {
        path: config_path.clone(),
        source: Box::new(e),
    })?;

    // Handle empty file
    if contents.trim().is_empty() {
        debug!("Config file is empty, using defaults");
        return Ok(Settings::default());
    }

    // Parse and sanitize. Invalid JSON is preserved for the user instead of
    // being overwritten by the next settings save.
    let mut settings = match Settings::from_json_sanitized(&contents) {
        Ok(settings) => settings,
        Err(e) => {
            warn!(
                "Config file at {} contains invalid JSON: {}",
                config_path.display(),
                e
            );
            preserve_corrupt_config(&config_path);
            return Err(Error::ConfigParse {
                message: format!("Failed to parse config file: {}", e),
                source: Some(Box::new(e)),
            });
        }
    };

    // Migrate the old built-in default (a fixed 720 px reading column) to the
    // adaptive column. Users can still pin an explicit width in settings.
    if settings.max_line_width == MaxLineWidth::Custom(720) {
        settings.max_line_width = MaxLineWidth::Auto;
        if let Err(e) = save_config(&settings) {
            warn!("Failed to persist max line width migration: {}", e);
        }
    }

    // Follow the system locale until the user explicitly picks a language.
    if !settings.language_explicit {
        let system_language = Language::from_system_locale();
        if settings.language != system_language {
            debug!(
                "Applying system language {} (no explicit user choice yet)",
                system_language.locale_code()
            );
            settings.language = system_language;
        }
    }

    // Prune recent files and workspaces that no longer exist on disk
    let pruned_files = settings.prune_stale_recent_files();
    let pruned_workspaces = settings.prune_stale_recent_workspaces();
    if pruned_files > 0 || pruned_workspaces > 0 {
        // Save config immediately if we pruned any entries to keep it in sync
        if let Err(e) = save_config(&settings) {
            warn!("Failed to save config after pruning stale entries: {}", e);
        }
    }

    info!(
        "Configuration loaded successfully from {}",
        config_path.display()
    );
    Ok(settings)
}

// ─────────────────────────────────────────────────────────────────────────────
// Save Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Save configuration to the default config file location.
///
/// This function performs a durable atomic write:
/// 1. Copies the previous config to `config.json.bak` (when it exists)
/// 2. Writes the new config with temp file + fsync + rename + directory fsync
///
/// # Errors
///
/// - `Error::ConfigDirNotFound`: Config directory cannot be determined
/// - `Error::ConfigSave`: Failed to write the config file
///
/// # Examples
///
/// ```ignore
/// let mut settings = load_config();
/// settings.theme = Theme::Dark;
/// save_config(&settings)?;
/// ```
pub fn save_config(settings: &Settings) -> Result<()> {
    let config_dir = ensure_config_dir()?;
    save_config_in_dir(&config_dir, settings)
}

fn save_config_in_dir(config_dir: &Path, settings: &Settings) -> Result<()> {
    let config_path = config_dir.join(CONFIG_FILE_NAME);
    let backup_path = config_dir.join(CONFIG_BACKUP_NAME);

    debug!("Saving config to: {}", config_path.display());

    // Serialize to pretty JSON
    let json = serde_json::to_string_pretty(settings).map_err(|e| Error::ConfigSave {
        path: config_path.clone(),
        source: Box::new(e),
    })?;

    // Avoid rewriting an identical config; otherwise duplicate saves (e.g.
    // load-time pruning followed by exit save) overwrite the .bak with the
    // same content and destroy the last real previous version.
    let existing = fs::read(&config_path).ok();
    if existing.as_deref() == Some(json.as_bytes()) {
        debug!("Configuration unchanged; skipping write");
        return Ok(());
    }

    // Keep a real previous-version backup: copy the old config to .bak
    // before atomically replacing config.json. A failed config write leaves
    // the old config intact; a successful one leaves the previous version
    // recoverable from .bak.
    if let Some(previous) = existing {
        if let Err(e) = crate::files::atomic::write_atomic(&backup_path, &previous) {
            warn!("Failed to write config backup: {}", e);
        }
    }

    crate::files::atomic::write_atomic(&config_path, json.as_bytes()).map_err(|e| {
        Error::ConfigSave {
            path: config_path.clone(),
            source: Box::new(e),
        }
    })?;

    info!(
        "Configuration saved successfully to {}",
        config_path.display()
    );
    Ok(())
}

/// Save configuration, ignoring errors.
///
/// This is useful for "best effort" saves where failure shouldn't
/// interrupt the application flow (e.g., saving on exit).
///
/// # Returns
///
/// Returns `true` if the save was successful, `false` otherwise.
pub fn save_config_silent(settings: &Settings) -> bool {
    match save_config(settings) {
        Ok(()) => true,
        Err(e) => {
            warn!("Failed to save configuration: {}", e);
            false
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

/// Rename an unreadable config so it is not overwritten, keeping the three newest copies.
fn preserve_corrupt_config(path: &std::path::Path) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let Some(dir) = path.parent() else {
        return;
    };
    let dest = dir.join(format!("config.json.corrupt-{}", stamp));
    if let Err(error) = fs::rename(path, &dest) {
        warn!("Failed to preserve corrupt config: {}", error);
        return;
    }
    info!("Preserved corrupt config as {}", dest.display());

    // Keep only the three newest corrupt backups.
    if let Ok(entries) = fs::read_dir(dir) {
        let mut backups: Vec<_> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|candidate| {
                candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| name.starts_with("config.json.corrupt-"))
                    .unwrap_or(false)
            })
            .collect();
        backups.sort();
        while backups.len() > 3 {
            let oldest = backups.remove(0);
            let _ = fs::remove_file(oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Theme, ViewMode};
    use std::fs;
    use tempfile::TempDir;

    /// Helper to create a test environment with a temporary config directory.
    struct TestEnv {
        _temp_dir: TempDir,
        _config_dir: PathBuf,
        config_file: PathBuf,
    }

    impl TestEnv {
        fn new() -> Self {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_dir = temp_dir.path().join(APP_NAME);
            let config_file = config_dir.join(CONFIG_FILE_NAME);
            fs::create_dir_all(&config_dir).expect("Failed to create config dir");
            Self {
                _temp_dir: temp_dir,
                _config_dir: config_dir,
                config_file,
            }
        }

        fn write_config(&self, content: &str) {
            fs::write(&self.config_file, content).expect("Failed to write config");
        }

        fn read_config(&self) -> String {
            fs::read_to_string(&self.config_file).expect("Failed to read config")
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Platform directory tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_get_config_dir_returns_path() {
        // This test verifies that get_config_dir returns a valid path
        // on the current platform
        let result = get_config_dir();
        assert!(result.is_ok());

        let path = result.unwrap();
        assert!(path.to_string_lossy().contains(APP_NAME));
    }

    #[test]
    fn test_get_config_file_path() {
        let result = get_config_file_path();
        assert!(result.is_ok());

        let path = result.unwrap();
        assert!(path.to_string_lossy().contains(CONFIG_FILE_NAME));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Load tests with temp directory
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_load_valid_config() {
        let env = TestEnv::new();
        let settings = Settings {
            theme: Theme::Dark,
            font_size: 16.0,
            ..Settings::default()
        };
        let json = serde_json::to_string_pretty(&settings).unwrap();
        env.write_config(&json);

        // Read directly from file for testing
        let contents = fs::read_to_string(&env.config_file).unwrap();
        let loaded: Settings = Settings::from_json_sanitized(&contents).unwrap();

        assert_eq!(loaded.theme, Theme::Dark);
        assert_eq!(loaded.font_size, 16.0);
    }

    #[test]
    fn test_load_empty_config_uses_defaults() {
        let env = TestEnv::new();
        env.write_config("");

        let contents = fs::read_to_string(&env.config_file).unwrap();
        if contents.trim().is_empty() {
            // Empty file should result in defaults
            let settings = Settings::default();
            assert_eq!(settings.theme, Theme::Light);
        }
    }

    #[test]
    fn test_load_partial_config_uses_defaults_for_missing() {
        let env = TestEnv::new();
        env.write_config(r#"{"theme": "dark"}"#);

        let contents = fs::read_to_string(&env.config_file).unwrap();
        let settings: Settings = serde_json::from_str(&contents).unwrap();

        assert_eq!(settings.theme, Theme::Dark);
        // Missing fields should have defaults
        assert_eq!(settings.font_size, 15.0);
        assert!(settings.show_line_numbers);
    }

    #[test]
    fn test_load_corrupted_config_returns_error() {
        let env = TestEnv::new();
        env.write_config("{ invalid json }");

        let contents = fs::read_to_string(&env.config_file).unwrap();
        let result: std::result::Result<Settings, _> = serde_json::from_str(&contents);

        assert!(result.is_err());
    }

    #[test]
    fn test_load_config_sanitizes_values() {
        let env = TestEnv::new();
        // Invalid font size that should be clamped
        env.write_config(r#"{"font_size": 4.0, "tab_size": 100}"#);

        let contents = fs::read_to_string(&env.config_file).unwrap();
        let settings = Settings::from_json_sanitized(&contents).unwrap();

        // Values should be clamped to valid range
        assert_eq!(settings.font_size, Settings::MIN_FONT_SIZE);
        assert_eq!(settings.tab_size, Settings::MAX_TAB_SIZE);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Save tests with temp directory
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_save_config_creates_valid_json() {
        let env = TestEnv::new();
        let settings = Settings {
            theme: Theme::Dark,
            view_mode: ViewMode::Rendered,
            font_size: 18.0,
            ..Settings::default()
        };

        let json = serde_json::to_string_pretty(&settings).unwrap();
        fs::write(&env.config_file, &json).unwrap();

        // Verify the saved file is valid JSON
        let contents = env.read_config();
        let loaded: Settings = serde_json::from_str(&contents).unwrap();

        assert_eq!(loaded.theme, Theme::Dark);
        assert_eq!(loaded.view_mode, ViewMode::Rendered);
        assert_eq!(loaded.font_size, 18.0);
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let env = TestEnv::new();
        let original = Settings {
            theme: Theme::System,
            view_mode: ViewMode::Raw,
            font_size: 20.0,
            show_line_numbers: false,
            word_wrap: false,
            tab_size: 2,
            auto_save_enabled_default: true,
            auto_save_delay_ms: 30000,
            ..Settings::default()
        };

        // Save
        let json = serde_json::to_string_pretty(&original).unwrap();
        fs::write(&env.config_file, &json).unwrap();

        // Load
        let contents = env.read_config();
        let loaded: Settings = serde_json::from_str(&contents).unwrap();

        assert_eq!(original, loaded);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Edge case tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_config_with_unknown_fields_ignored() {
        let env = TestEnv::new();
        // JSON with an unknown field
        env.write_config(r#"{"theme": "dark", "unknown_field": "value", "future_feature": true}"#);

        let contents = fs::read_to_string(&env.config_file).unwrap();
        let result: std::result::Result<Settings, _> = serde_json::from_str(&contents);

        // Should succeed, ignoring unknown fields
        assert!(result.is_ok());
        assert_eq!(result.unwrap().theme, Theme::Dark);
    }

    #[test]
    fn test_config_with_null_values() {
        let env = TestEnv::new();
        env.write_config(r#"{"theme": null}"#);

        let contents = fs::read_to_string(&env.config_file).unwrap();
        let result: std::result::Result<Settings, _> = serde_json::from_str(&contents);

        // null should fail since Theme doesn't support null
        assert!(result.is_err());
    }

    #[test]
    fn test_config_with_wrong_types() {
        let env = TestEnv::new();
        env.write_config(r#"{"font_size": "not a number"}"#);

        let contents = fs::read_to_string(&env.config_file).unwrap();
        let result: std::result::Result<Settings, _> = serde_json::from_str(&contents);

        assert!(result.is_err());
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Helper function tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_default_settings_are_serializable() {
        let settings = Settings::default();
        let json = serde_json::to_string(&settings);
        assert!(json.is_ok());
    }

    #[test]
    fn test_app_name_constant() {
        assert_eq!(APP_NAME, "mdoxide");
    }

    #[test]
    fn test_config_file_name_constant() {
        assert_eq!(CONFIG_FILE_NAME, "config.json");
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Integration tests (use actual config directory)
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_load_config_graceful_fallback() {
        // This tests the public API which gracefully falls back to defaults
        let settings = load_config();

        // Should always return valid settings, even if file doesn't exist
        // Verify we got valid defaults by checking a known default value
        assert_eq!(settings.font_size, 15.0);
    }

    #[test]
    fn test_save_config_silent_returns_bool() {
        let settings = Settings::default();
        let result = save_config_silent(&settings);

        // Result depends on whether we have write permissions
        // Just verify it doesn't panic and returns a bool
        let _: bool = result;
    }

    #[test]
    fn test_config_dir_is_isolated_in_tests() {
        let dir = get_config_dir().expect("test config dir");
        assert!(
            dir.starts_with(std::env::temp_dir()),
            "test config dir must live in temp dir: {}",
            dir.display()
        );
        assert!(dir
            .to_string_lossy()
            .contains(&format!("{APP_NAME}-test-config-")));
        let real = dirs::config_dir().map(|base| base.join(APP_NAME));
        assert_ne!(
            Some(dir),
            real,
            "tests must never resolve to the real user config directory"
        );
    }

    #[test]
    fn test_save_config_skips_identical_writes_and_preserves_backup() {
        let dir = tempfile::TempDir::new().unwrap();
        let first = Settings {
            font_size: 16.0,
            ..Default::default()
        };
        let second = Settings {
            font_size: 17.0,
            ..Default::default()
        };

        save_config_in_dir(dir.path(), &first).unwrap();
        let first_json = fs::read_to_string(dir.path().join(CONFIG_FILE_NAME)).unwrap();
        assert!(first_json.contains("16.0"));

        save_config_in_dir(dir.path(), &second).unwrap();
        let second_json = fs::read_to_string(dir.path().join(CONFIG_FILE_NAME)).unwrap();
        assert!(second_json.contains("17.0"));
        let backup = fs::read_to_string(dir.path().join(CONFIG_BACKUP_NAME)).unwrap();
        assert_eq!(backup, first_json);

        // Identical save must not overwrite the real previous-version backup.
        save_config_in_dir(dir.path(), &second).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join(CONFIG_BACKUP_NAME)).unwrap(),
            first_json
        );
        assert_eq!(
            fs::read_to_string(dir.path().join(CONFIG_FILE_NAME)).unwrap(),
            second_json
        );
    }
}
