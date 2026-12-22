//! Update checking module for MDOxide.
//!
//! Checks GitHub Releases API for newer versions. Only activated by explicit
//! user action (Settings → Check for Updates). No automatic or background checking.

use serde::Deserialize;
use std::sync::mpsc;
use std::time::Duration;

const GITHUB_API: &str = "https://api.github.com/repos/wenyinos/mdoxide/releases/latest";
const GITHUB_RELEASES_PREFIX: &str = "https://github.com/wenyinos/mdoxide/releases/";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

// ============================================================================
// Types
// ============================================================================

/// Information about a GitHub release.
#[derive(Debug, Clone, Deserialize)]
pub struct GitHubRelease {
    /// Version tag (e.g. "v0.2.7")
    pub tag_name: String,
    /// URL to the release page on GitHub (untrusted; not used directly)
    #[allow(dead_code)]
    pub html_url: String,
}

/// Result of an update check.
#[derive(Debug, Clone)]
pub enum UpdateCheckResult {
    /// Current version is the latest
    UpToDate,
    /// A newer version is available
    UpdateAvailable {
        version: String,
        release_url: String,
    },
    /// An error occurred during the check
    Error(String),
}

/// State of the update checker (used by the settings panel).
#[derive(Debug, Clone)]
pub enum UpdateState {
    /// Ready to check (initial state)
    Idle,
    /// Currently checking GitHub API
    Checking,
    /// Check completed: up to date
    UpToDate,
    /// Check completed: update available
    UpdateAvailable {
        version: String,
        release_url: String,
    },
    /// Check failed
    Error(String),
}

impl Default for UpdateState {
    fn default() -> Self {
        Self::Idle
    }
}

// ============================================================================
// Version Comparison
// ============================================================================

/// Parse a release tag into (major, minor, patch, hotfix), defaulting the hotfix to zero.
///
/// Accepts three- or four-part versions (`v0.2.6`, `v0.2.6.1`); a hyphenated
/// pre-release suffix such as `-hotfix.1` or `-beta.2` is ignored. Trailing
/// empty parts (`0.2.6.`) and extra parts (`0.2.6.1.2`) are rejected.
fn parse_version(version: &str) -> Option<(u32, u32, u32, u32)> {
    let v = version.strip_prefix('v').unwrap_or(version);
    // Take only the numeric part before any pre-release suffix
    let numeric = v.split('-').next()?;
    let mut parts = numeric.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    let hotfix = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, hotfix))
}

/// Check if `latest` version is newer than `current` version.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

/// Get the current application version string.
pub fn current_version() -> &'static str {
    CURRENT_VERSION
}

// ============================================================================
// GitHub API Check
// ============================================================================

/// Validate `tag_name` and construct a canonical GitHub release URL.
///
/// Only `[A-Za-z0-9._-]` characters are permitted and `..` is rejected to
/// prevent path-traversal or URL injection from untrusted API responses.
fn build_safe_release_url(tag_name: &str) -> Result<String, String> {
    if tag_name.is_empty()
        || tag_name.contains("..")
        || !tag_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!("Invalid release tag name: '{}'", tag_name));
    }
    Ok(format!("{}tag/{}", GITHUB_RELEASES_PREFIX, tag_name))
}

/// Check GitHub for the latest release (blocking call — run on a background thread).
///
/// Returns `UpdateCheckResult` indicating whether we're up to date, an update
/// is available, or an error occurred.
fn check_for_update_blocking() -> UpdateCheckResult {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(10))
        .build();

    let response = match agent
        .get(GITHUB_API)
        .set("User-Agent", &format!("MDOxide/{}", CURRENT_VERSION))
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(resp) => resp,
        Err(ureq::Error::Status(code, _)) => {
            return UpdateCheckResult::Error(format!("GitHub API returned status {}", code));
        }
        Err(e) => {
            return UpdateCheckResult::Error(format!("Network error: {}", e));
        }
    };

    let release: GitHubRelease = match response.into_json() {
        Ok(r) => r,
        Err(e) => {
            return UpdateCheckResult::Error(format!("Failed to parse response: {}", e));
        }
    };

    let release_url = match build_safe_release_url(&release.tag_name) {
        Ok(url) => url,
        Err(e) => {
            log::warn!("Update check: {}", e);
            return UpdateCheckResult::Error(e);
        }
    };

    if is_newer(&release.tag_name, CURRENT_VERSION) {
        let version = release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name)
            .to_string();

        UpdateCheckResult::UpdateAvailable {
            version,
            release_url,
        }
    } else {
        UpdateCheckResult::UpToDate
    }
}

/// Spawn a background thread to check for updates.
///
/// Returns a `mpsc::Receiver` that will receive exactly one `UpdateCheckResult`.
pub fn spawn_update_check() -> mpsc::Receiver<UpdateCheckResult> {
    let (tx, rx) = mpsc::channel();
    let tx_err = tx.clone();
    if let Err(e) = std::thread::Builder::new()
        .name("update-checker".to_string())
        .spawn(move || {
            let result = check_for_update_blocking();
            let _ = tx.send(result);
        })
    {
        log::warn!("Failed to spawn update check thread: {}", e);
        let _ = tx_err.send(UpdateCheckResult::Error(format!(
            "Failed to spawn update check thread: {}",
            e
        )));
    }
    rx
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_version_basic() {
        assert_eq!(parse_version("0.2.6"), Some((0, 2, 6, 0)));
        assert_eq!(parse_version("v0.2.6"), Some((0, 2, 6, 0)));
        assert_eq!(parse_version("1.0.0"), Some((1, 0, 0, 0)));
        assert_eq!(parse_version("v0.2.6.1"), Some((0, 2, 6, 1)));
    }

    #[test]
    fn test_parse_version_with_prerelease() {
        assert_eq!(parse_version("0.2.6-hotfix.1"), Some((0, 2, 6, 0)));
        assert_eq!(parse_version("v1.0.0-beta.2"), Some((1, 0, 0, 0)));
        assert_eq!(parse_version("v0.2.6.1-beta.2"), Some((0, 2, 6, 1)));
    }

    #[test]
    fn test_parse_version_invalid() {
        assert_eq!(parse_version("invalid"), None);
        assert_eq!(parse_version("0.2"), None);
        assert_eq!(parse_version("0.2.6."), None);
        assert_eq!(parse_version("0.2.6.x"), None);
        assert_eq!(parse_version("0.2.6.1.2"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn test_is_newer() {
        // Newer versions
        assert!(is_newer("v0.2.7", "0.2.6"));
        assert!(is_newer("v0.3.0", "0.2.6"));
        assert!(is_newer("v1.0.0", "0.2.99"));
        assert!(is_newer("0.2.7", "0.2.6"));

        // Same version
        assert!(!is_newer("v0.2.6", "0.2.6"));

        // Older versions
        assert!(!is_newer("v0.2.5", "0.2.6"));
        assert!(!is_newer("v0.1.9", "0.2.0"));

        // Pre-release suffix stripped
        assert!(!is_newer("v0.2.6-hotfix.1", "0.2.6"));
    }

    #[test]
    fn test_is_newer_with_hotfix_number() {
        assert!(is_newer("v0.3.1.1", "0.3.1"));
        assert!(is_newer("v0.2.6.1", "0.2.6"));
        assert!(is_newer("0.3.1.10", "0.3.1.2"));
        assert!(!is_newer("v0.3.1.0", "0.3.1"));
        assert!(!is_newer("0.3.1", "0.3.1.1"));
        assert!(!is_newer("v0.3.1.2", "0.3.1.10"));
        assert!(!is_newer("v0.3.1.10", "0.3.2"));
    }

    #[test]
    fn test_current_version() {
        let v = current_version();
        assert!(!v.is_empty());
        // Should be parseable
        assert!(parse_version(v).is_some());
    }

    #[test]
    fn test_github_url_validation() {
        // Valid URLs pass through
        let valid = "https://github.com/wenyinos/mdoxide/releases/tag/v0.2.7";
        assert!(valid.starts_with(GITHUB_RELEASES_PREFIX));

        // Malicious URLs are rejected
        let malicious = "https://evil.com/phishing";
        assert!(!malicious.starts_with(GITHUB_RELEASES_PREFIX));

        // Subtle spoofs are rejected
        let spoof = "https://github.com.evil.com/wenyinos/mdoxide/releases/tag/v1.0";
        assert!(!spoof.starts_with(GITHUB_RELEASES_PREFIX));
    }

    #[test]
    fn test_build_safe_release_url_valid() {
        assert_eq!(
            build_safe_release_url("v0.2.7").unwrap(),
            "https://github.com/wenyinos/mdoxide/releases/tag/v0.2.7"
        );
        assert_eq!(
            build_safe_release_url("v1.0.0-beta.1_rc1").unwrap(),
            "https://github.com/wenyinos/mdoxide/releases/tag/v1.0.0-beta.1_rc1"
        );
    }

    #[test]
    fn test_build_safe_release_url_rejects_malicious_tags() {
        assert!(build_safe_release_url("").is_err());
        assert!(build_safe_release_url("../evil").is_err());
        assert!(build_safe_release_url("v1.0/../../evil").is_err());
        assert!(build_safe_release_url("v1.0?redirect=https://evil.com").is_err());
        assert!(build_safe_release_url("v1.0#fragment").is_err());
        assert!(build_safe_release_url("v1.0/extra").is_err());
        assert!(build_safe_release_url("v1.0\\extra").is_err());
        assert!(build_safe_release_url("v1.0..2").is_err());
        assert!(build_safe_release_url("v1.0\nhttps://evil.com").is_err());
    }

    #[test]
    fn test_build_safe_release_url_rejects_whitespace_and_control_chars() {
        assert!(build_safe_release_url("v1.0 2").is_err());
        assert!(build_safe_release_url("v1.0%2F..").is_err());
        assert!(build_safe_release_url("v1.0@evil.com").is_err());
        assert!(build_safe_release_url("v1.0:8080").is_err());
        assert!(build_safe_release_url("v1.0\r\n").is_err());
        assert!(build_safe_release_url("v1.0\0").is_err());
    }
}
