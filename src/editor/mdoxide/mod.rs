//! MDOxide editor module - custom text editor widget for MDOxide.
//!
//! This module provides a high-performance text editor with:
//! - Rope-based text storage (`TextBuffer`)
//! - Virtual scrolling (`ViewState`)
//! - Galley caching (`LineCache`)
//! - Operation-based undo/redo (`EditHistory`)
//! - Modular input handling and rendering

mod buffer;
mod cursor;
mod editing;
mod editor;
mod find_replace;
mod formatting;
pub(crate) mod grapheme;
mod highlights;
mod history;
mod ime;
mod input;
mod line_cache;
mod mouse;
mod rendering;
mod search;
mod selection;
mod shaping;
mod syntax;
mod view;
pub mod vim;

// Re-export the main types for external use
pub use cursor::Cursor;
pub use editor::MDOxideEditor;
pub use history::{compute_edit_ops, EditHistory, EditOperation};
