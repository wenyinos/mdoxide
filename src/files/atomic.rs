//! Compatibility wrapper for crash-safe atomic writes.
//!
//! The implementation lives in [`crate::files::safe_write`] (ported from
//! Ferrite #207). It writes a temporary sibling file, fsyncs it, follows
//! symlinks to their final target, and replaces the document only after the
//! new bytes are complete. On Windows an existing document is replaced with
//! `ReplaceFileW`, which keeps its ACL, attributes and alternate data streams.

use std::io;
use std::path::Path;

/// Write `bytes` to `path` atomically, preserving the target's permissions.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    crate::files::safe_write::write_replace(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn write_atomic_delegates_to_safe_replace() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("note.md");
        fs::write(&path, "old").unwrap();

        write_atomic(&path, b"new content").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "new content");
        assert!(!crate::files::safe_write::is_save_temp_file(&path));
    }
}
