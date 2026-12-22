//! File system watcher for workspace mode.
//!
//! Watches the workspace root for file system changes and notifies
//! the application when files are created, modified, or deleted.

// Allow dead code - includes FileRenamed event and root_path accessor for future
// file rename detection and watcher management
#![allow(dead_code)]

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

/// File system events that the workspace cares about.
#[derive(Debug, Clone)]
pub enum WorkspaceEvent {
    /// A file was modified externally
    FileModified(PathBuf),
    /// A file was created
    FileCreated(PathBuf),
    /// A file was deleted
    FileDeleted(PathBuf),
    /// A file was renamed (from, to)
    FileRenamed(PathBuf, PathBuf),
    /// The watcher encountered an error
    Error(String),
}

/// Manages file system watching for a workspace.
#[derive(Debug)]
pub struct WorkspaceWatcher {
    /// The internal notify watcher
    _watcher: RecommendedWatcher,
    /// Receiver for file system events
    receiver: Receiver<WorkspaceEvent>,
    /// Root path being watched
    root_path: PathBuf,
}

impl WorkspaceWatcher {
    /// Create a new workspace watcher for the given root path.
    ///
    /// Returns an error if the watcher cannot be created.
    pub fn new(root_path: PathBuf) -> Result<Self, String> {
        let (tx, rx) = channel();

        // Create the watcher with a debounce of 500ms
        let tx_clone = tx.clone();
        let watcher = RecommendedWatcher::new(
            move |result: Result<Event, notify::Error>| {
                Self::handle_event(result, &tx_clone);
            },
            Config::default().with_poll_interval(Duration::from_millis(500)),
        )
        .map_err(|e| format!("Failed to create file watcher: {}", e))?;

        let mut instance = Self {
            _watcher: watcher,
            receiver: rx,
            root_path: root_path.clone(),
        };

        // Start watching the root path
        instance.watch_path(&root_path)?;

        Ok(instance)
    }

    /// Start watching `path` directory-by-directory using `NonRecursive`,
    /// skipping `.git`, `node_modules`, and `target` subtrees.
    fn watch_path(&mut self, path: &Path) -> Result<(), String> {
        self._watcher
            .watch(path, RecursiveMode::NonRecursive)
            .map_err(|e| format!("Failed to watch path {}: {}", path.display(), e))?;

        for entry in walkdir::WalkDir::new(path)
            .max_depth(32)
            .into_iter()
            .filter_entry(|entry| {
                if entry.path() == path {
                    return true;
                }
                if !entry.file_type().is_dir() {
                    return false;
                }
                let name = entry.file_name().to_string_lossy();
                !matches!(name.as_ref(), ".git" | "node_modules" | "target")
            })
            .filter_map(|e| e.ok())
        {
            if entry.path() == path || !entry.file_type().is_dir() {
                continue;
            }
            if let Err(e) = self
                ._watcher
                .watch(entry.path(), RecursiveMode::NonRecursive)
            {
                log::debug!("Skipping watch on {}: {}", entry.path().display(), e);
            }
        }

        Ok(())
    }

    /// Handle a raw notify event and convert to WorkspaceEvent.
    fn handle_event(result: Result<Event, notify::Error>, tx: &Sender<WorkspaceEvent>) {
        match result {
            Ok(event) => {
                for path in event.paths {
                    let workspace_event = match event.kind {
                        EventKind::Create(_) => Some(WorkspaceEvent::FileCreated(path)),
                        EventKind::Modify(_) => Some(WorkspaceEvent::FileModified(path)),
                        EventKind::Remove(_) => Some(WorkspaceEvent::FileDeleted(path)),
                        // Other events (Access, Other) - ignore for now
                        _ => None,
                    };

                    if let Some(evt) = workspace_event {
                        let _ = tx.send(evt);
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(WorkspaceEvent::Error(e.to_string()));
            }
        }
    }

    /// Poll for pending workspace events.
    ///
    /// Returns all events that have occurred since the last poll.
    /// This is non-blocking.
    pub fn poll_events(&self) -> Vec<WorkspaceEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.receiver.try_recv() {
            events.push(event);
        }
        events
    }

    /// Get the root path being watched.
    pub fn root_path(&self) -> &PathBuf {
        &self.root_path
    }
}

/// Filter events to exclude hidden/ignored paths.
pub fn filter_events(
    events: Vec<WorkspaceEvent>,
    hidden_patterns: &[String],
) -> Vec<WorkspaceEvent> {
    events
        .into_iter()
        .filter(|event| {
            let path = match event {
                WorkspaceEvent::FileModified(p)
                | WorkspaceEvent::FileCreated(p)
                | WorkspaceEvent::FileDeleted(p) => p,
                WorkspaceEvent::FileRenamed(_, to) => to,
                WorkspaceEvent::Error(_) => return true, // Always pass through errors
            };

            // A save's own temporary file is created and renamed away within
            // the save; it must not refresh the workspace tree (#207).
            if crate::files::safe_write::is_save_temp_file(path) {
                return false;
            }

            // Check if any component of the path matches a hidden pattern (exact or glob)
            for component in path.components() {
                if let std::path::Component::Normal(name) = component {
                    let name_str = name.to_string_lossy();
                    for pattern in hidden_patterns {
                        if matches_component_pattern(&name_str, pattern) {
                            return false;
                        }
                    }
                }
            }

            true
        })
        .collect()
}

/// Match a single path component against an exact name or simple glob pattern (`*` / `?`).
fn matches_component_pattern(component: &str, pattern: &str) -> bool {
    if !pattern.contains('*') && !pattern.contains('?') {
        return component == pattern;
    }
    let p_chars: Vec<char> = pattern.chars().collect();
    let s_chars: Vec<char> = component.chars().collect();
    let (pn, sn) = (p_chars.len(), s_chars.len());
    let mut dp = vec![false; sn + 1];
    dp[0] = true;
    for pc in p_chars {
        let mut next = vec![false; sn + 1];
        if pc == '*' {
            let mut any = false;
            for j in 0..=sn {
                if dp[j] {
                    any = true;
                }
                next[j] = any;
            }
        } else {
            for j in 0..sn {
                if dp[j] && (pc == '?' || pc == s_chars[j]) {
                    next[j + 1] = true;
                }
            }
        }
        dp = next;
        let _ = pn;
    }
    dp[sn]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_filter_events_passes_non_hidden() {
        let events = vec![
            WorkspaceEvent::FileModified(PathBuf::from("/workspace/src/main.rs")),
            WorkspaceEvent::FileCreated(PathBuf::from("/workspace/docs/readme.md")),
        ];
        let hidden = vec![".git".to_string(), "node_modules".to_string()];

        let filtered = filter_events(events, &hidden);
        assert_eq!(filtered.len(), 2);
    }

    #[test]
    fn test_filter_events_removes_hidden() {
        let events = vec![
            WorkspaceEvent::FileModified(PathBuf::from("/workspace/.git/config")),
            WorkspaceEvent::FileCreated(PathBuf::from("/workspace/node_modules/foo/index.js")),
            WorkspaceEvent::FileDeleted(PathBuf::from("/workspace/src/main.rs")),
        ];
        let hidden = vec![".git".to_string(), "node_modules".to_string()];

        let filtered = filter_events(events, &hidden);
        assert_eq!(filtered.len(), 1);
        match &filtered[0] {
            WorkspaceEvent::FileDeleted(p) => {
                assert!(p.to_string_lossy().contains("main.rs"));
            }
            _ => panic!("Expected FileDeleted event"),
        }
    }

    #[test]
    fn test_filter_events_passes_errors() {
        let events = vec![WorkspaceEvent::Error("Test error".to_string())];
        let hidden = vec![".git".to_string()];

        let filtered = filter_events(events, &hidden);
        assert_eq!(filtered.len(), 1);
    }

    #[test]
    fn test_filter_events_drops_save_temp_files() {
        // A save writes `.mdoxide-save-*.tmp` and renames it over the document (#207).
        let temp = PathBuf::from("/workspace/.mdoxide-save-note.md-42-0.tmp");
        let doc = PathBuf::from("/workspace/note.md");
        let events = vec![
            WorkspaceEvent::FileCreated(temp.clone()),
            WorkspaceEvent::FileModified(temp),
            WorkspaceEvent::FileModified(doc.clone()),
        ];

        let filtered = filter_events(events, &[]);
        assert_eq!(filtered.len(), 1);
        assert!(matches!(&filtered[0], WorkspaceEvent::FileModified(p) if *p == doc));
    }

    #[test]
    fn test_filter_events_exact_component_does_not_match_substring() {
        let doc = PathBuf::from("/workspace/target_notes.md");
        let build_artifact = PathBuf::from("/workspace/target/debug/app");
        let events = vec![
            WorkspaceEvent::FileModified(doc.clone()),
            WorkspaceEvent::FileModified(build_artifact),
        ];
        let filtered = filter_events(events, &["target".to_string()]);
        assert_eq!(filtered.len(), 1);
        assert!(matches!(&filtered[0], WorkspaceEvent::FileModified(p) if *p == doc));
    }
}
