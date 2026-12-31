# Check for Updates

Manual update checker accessed via **Settings → About → Check for Updates**.

## Overview

MDOxide is an offline-first application. The update checker is the **only** feature that contacts the internet, and it runs **only** when the user explicitly clicks the button. There is no automatic, background, or periodic checking.

## Architecture

```
User clicks button
        │
        ▼
┌──────────────────┐     mpsc channel     ┌──────────────────┐
│  Settings Panel  │ ◄─────────────────── │ Background Thread │
│  (polls rx each  │                      │  (ureq GET to    │
│   frame while    │                      │   GitHub API)    │
│   Checking)      │                      └──────────────────┘
└──────────────────┘
        │
        ▼
  UpdateState displayed inline:
  - Idle → show button
  - Checking → spinner
  - UpToDate → green checkmark
  - UpdateAvailable → card with version + link
  - Error → red message + retry
```

### Key Files

| File | Purpose |
|------|---------|
| `src/update.rs` | Update module: GitHub API, version comparison, URL validation |
| `src/ui/settings/about.rs` | About section UI, `UpdateState` polling, result display |
| `locales/en.yaml` | Translation keys under `settings.about.*` |

## Security Model

This is documented explicitly because it's the only internet-touching code in the app.

### What we send
- **One HTTPS GET** to `https://api.github.com/repos/wenyinos/mdoxide/releases/latest`
- **Headers**: `User-Agent: MDOxide/<version>`, `Accept: application/vnd.github+json`
- **No cookies, tokens, telemetry, or user data**

### What we receive and process
- JSON with two fields: `tag_name` (string) and `html_url` (string)
- Deserialized via `serde` into a flat struct — no dynamic evaluation

### URL validation
The untrusted `html_url` from the API response is **discarded**. The release URL is rebuilt from `tag_name` after whitelist validation (`build_safe_release_url`: only `[A-Za-z0-9._-]`, rejects `..` and empty strings):

```rust
const GITHUB_RELEASES_PREFIX: &str = "https://github.com/wenyinos/mdoxide/releases/";

fn build_safe_release_url(tag_name: &str) -> Result<String, String> {
    // rejects empty, "..", and any character outside [A-Za-z0-9._-]
    Ok(format!("{}tag/{}", GITHUB_RELEASES_PREFIX, tag_name))
}
```

This prevents a compromised API response from redirecting users to a malicious site.

### TLS
- Uses `rustls` (pure-Rust TLS, no OpenSSL C bindings)
- Certificate validation via `webpki-roots` (Mozilla root certificates)
- No certificate pinning beyond standard CA validation

### Dependencies added

| Crate | Purpose | Notes |
|-------|---------|-------|
| `ureq` 2.x | HTTP client | Lightweight, blocking, no tokio required |
| `rustls` | TLS | Pure Rust, widely audited |
| `ring` | Crypto primitives | Used by rustls |
| `webpki-roots` | CA certificates | Mozilla root store |

## Version Comparison

Versions are compared as `(major, minor, patch, hotfix)` tuples (hotfix defaults to `0`). A hyphenated pre-release suffix such as `-hotfix.1` or `-beta.2` is ignored; trailing empty parts (`0.2.6.`) and extra parts (`0.2.6.1.2`) are rejected:

```rust
parse_version("v0.2.6-hotfix.1") → Some((0, 2, 6, 0))
parse_version("v0.2.6.1")        → Some((0, 2, 6, 1))
parse_version("0.2.6.")          → None

is_newer("v0.2.7", "0.2.6")           → true
is_newer("v0.2.6.1", "0.2.6")         → true
is_newer("v0.2.6-hotfix.1", "0.2.6")  → false (same base version)
```

## UI States

The `UpdateState` enum drives what the About section displays:

| State | Display |
|-------|---------|
| `Idle` | "Check for Updates" button |
| `Checking` | Spinner + "Checking for updates..." |
| `UpToDate` | Green "✓ You're on the latest version!" + "Check Again" |
| `UpdateAvailable` | Card with version comparison + "View Release & Download" button |
| `Error` | Red warning + error message + "Try Again" button |

The `UpdateAvailable` state opens the GitHub release page in the user's default browser when they click the link — no in-app downloading.

## Threading Model

The HTTP request runs on a dedicated background thread (`update-checker`) to avoid blocking the UI. Communication uses a standard `mpsc::channel`:

1. Button click → `spawn_update_check()` creates thread + returns `Receiver`
2. Settings panel stores the receiver and sets state to `Checking`
3. Each frame, `try_recv()` polls for the result (non-blocking)
4. While checking, `request_repaint_after(100ms)` ensures we poll regularly
5. On result, state transitions and receiver is dropped

## Tests

Located in `src/update.rs`:

- `test_parse_version_basic` — 3-part and 4-part version strings
- `test_parse_version_with_prerelease` — strips `-hotfix.1`, `-beta.2`
- `test_parse_version_invalid` — graceful `None` for bad input
- `test_is_newer` / `test_is_newer_with_hotfix_number` — comparison matrix including four-part hotfixes
- `test_current_version` — `env!("CARGO_PKG_VERSION")` is parseable
- `test_github_url_validation` — legacy URL prefix check
- `test_build_safe_release_url_valid` / `_rejects_malicious_tags` / `_rejects_whitespace_and_control_chars` — whitelist and path-traversal rejection
