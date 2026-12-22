//! Configuration module for MDOxide
//!
//! This module handles user preferences and application settings,
//! including serialization/deserialization to/from JSON and
//! persistent storage to platform-specific directories.
//!
//! The session submodule provides crash-safe session state persistence
//! for restoring tabs and editor state after crashes or restarts.
//!
//! The snippets submodule provides user-defined text expansions
//! with built-in date/time snippets.

mod persistence;
mod session;
mod settings;
mod size_policy;
mod snippets;

pub use persistence::*;
pub use session::*;
pub use settings::*;
pub use size_policy::*;
pub use snippets::*;
