//! Keyboard shortcut configuration types and defaults.

use eframe::egui;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Keyboard Shortcut Configuration
// ─────────────────────────────────────────────────────────────────────────────

/// Modifier keys for keyboard shortcuts (serializable wrapper for egui::Modifiers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct KeyModifiers {
    /// Ctrl key (Command on macOS)
    #[serde(default)]
    pub ctrl: bool,
    /// Shift key
    #[serde(default)]
    pub shift: bool,
    /// Alt key (Option on macOS)
    #[serde(default)]
    pub alt: bool,
    /// Raw Ctrl key (physical Ctrl on all platforms, including macOS)
    /// This is used for shortcuts that need the actual Ctrl key, not Command on macOS
    #[serde(default)]
    pub raw_ctrl: bool,
}

impl KeyModifiers {
    /// Create modifiers with only Ctrl/Command
    pub const fn ctrl() -> Self {
        Self {
            ctrl: true,
            shift: false,
            alt: false,
            raw_ctrl: false,
        }
    }

    /// Create modifiers with Ctrl+Shift
    pub const fn ctrl_shift() -> Self {
        Self {
            ctrl: true,
            shift: true,
            alt: false,
            raw_ctrl: false,
        }
    }

    /// Create modifiers with Ctrl/Command + Alt
    pub const fn ctrl_alt() -> Self {
        Self {
            ctrl: true,
            shift: false,
            alt: true,
            raw_ctrl: false,
        }
    }

    /// Create modifiers with only Alt
    pub const fn alt() -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: true,
            raw_ctrl: false,
        }
    }

    /// Create modifiers with only Shift
    pub const fn shift() -> Self {
        Self {
            ctrl: false,
            shift: true,
            alt: false,
            raw_ctrl: false,
        }
    }

    /// No modifiers
    pub const fn none() -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            raw_ctrl: false,
        }
    }

    /// Create modifiers with only raw Ctrl (physical Ctrl key on all platforms)
    /// This is used for shortcuts that need the actual Ctrl key, not Command on macOS
    pub const fn raw_ctrl() -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            raw_ctrl: true,
        }
    }

    /// Convert to egui::Modifiers for comparison
    pub fn to_egui(&self) -> egui::Modifiers {
        let mut mods = egui::Modifiers::NONE;
        if self.ctrl {
            mods = mods | egui::Modifiers::COMMAND;
        }
        if self.shift {
            mods = mods | egui::Modifiers::SHIFT;
        }
        if self.alt {
            mods = mods | egui::Modifiers::ALT;
        }
        // Note: raw_ctrl is handled specially in KeyBinding::matches()
        mods
    }

    /// Create from egui::Modifiers
    pub fn from_egui(mods: &egui::Modifiers) -> Self {
        Self {
            ctrl: mods.command,
            shift: mods.shift,
            alt: mods.alt,
            raw_ctrl: false, // raw_ctrl is only set explicitly, not from egui input
        }
    }

    /// Get display string for the modifiers
    pub fn display_string(&self) -> String {
        let mut parts = Vec::new();
        if self.raw_ctrl {
            parts.push("Ctrl"); // Always show "Ctrl" for raw_ctrl, even on macOS
        } else if self.ctrl {
            parts.push(if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            });
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push(if cfg!(target_os = "macos") {
                "Option"
            } else {
                "Alt"
            });
        }
        parts.join("+")
    }
}

/// Key codes for keyboard shortcuts (serializable wrapper).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyCode {
    // Letters
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    // Numbers
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,
    // Function keys
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    // Special keys
    Escape,
    Tab,
    Backspace,
    Enter,
    Space,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    // Punctuation
    Comma,
    Period,
    Semicolon,
    Colon,
    OpenBracket,
    CloseBracket,
    Backslash,
    Slash,
    Minus,
    Equals,
    Backtick,
}

impl KeyCode {
    /// Convert to egui::Key
    pub fn to_egui(&self) -> egui::Key {
        match self {
            // Letters
            KeyCode::A => egui::Key::A,
            KeyCode::B => egui::Key::B,
            KeyCode::C => egui::Key::C,
            KeyCode::D => egui::Key::D,
            KeyCode::E => egui::Key::E,
            KeyCode::F => egui::Key::F,
            KeyCode::G => egui::Key::G,
            KeyCode::H => egui::Key::H,
            KeyCode::I => egui::Key::I,
            KeyCode::J => egui::Key::J,
            KeyCode::K => egui::Key::K,
            KeyCode::L => egui::Key::L,
            KeyCode::M => egui::Key::M,
            KeyCode::N => egui::Key::N,
            KeyCode::O => egui::Key::O,
            KeyCode::P => egui::Key::P,
            KeyCode::Q => egui::Key::Q,
            KeyCode::R => egui::Key::R,
            KeyCode::S => egui::Key::S,
            KeyCode::T => egui::Key::T,
            KeyCode::U => egui::Key::U,
            KeyCode::V => egui::Key::V,
            KeyCode::W => egui::Key::W,
            KeyCode::X => egui::Key::X,
            KeyCode::Y => egui::Key::Y,
            KeyCode::Z => egui::Key::Z,
            // Numbers
            KeyCode::Num0 => egui::Key::Num0,
            KeyCode::Num1 => egui::Key::Num1,
            KeyCode::Num2 => egui::Key::Num2,
            KeyCode::Num3 => egui::Key::Num3,
            KeyCode::Num4 => egui::Key::Num4,
            KeyCode::Num5 => egui::Key::Num5,
            KeyCode::Num6 => egui::Key::Num6,
            KeyCode::Num7 => egui::Key::Num7,
            KeyCode::Num8 => egui::Key::Num8,
            KeyCode::Num9 => egui::Key::Num9,
            // Function keys
            KeyCode::F1 => egui::Key::F1,
            KeyCode::F2 => egui::Key::F2,
            KeyCode::F3 => egui::Key::F3,
            KeyCode::F4 => egui::Key::F4,
            KeyCode::F5 => egui::Key::F5,
            KeyCode::F6 => egui::Key::F6,
            KeyCode::F7 => egui::Key::F7,
            KeyCode::F8 => egui::Key::F8,
            KeyCode::F9 => egui::Key::F9,
            KeyCode::F10 => egui::Key::F10,
            KeyCode::F11 => egui::Key::F11,
            KeyCode::F12 => egui::Key::F12,
            // Special keys
            KeyCode::Escape => egui::Key::Escape,
            KeyCode::Tab => egui::Key::Tab,
            KeyCode::Backspace => egui::Key::Backspace,
            KeyCode::Enter => egui::Key::Enter,
            KeyCode::Space => egui::Key::Space,
            KeyCode::ArrowLeft => egui::Key::ArrowLeft,
            KeyCode::ArrowRight => egui::Key::ArrowRight,
            KeyCode::ArrowUp => egui::Key::ArrowUp,
            KeyCode::ArrowDown => egui::Key::ArrowDown,
            KeyCode::Home => egui::Key::Home,
            KeyCode::End => egui::Key::End,
            KeyCode::PageUp => egui::Key::PageUp,
            KeyCode::PageDown => egui::Key::PageDown,
            KeyCode::Insert => egui::Key::Insert,
            KeyCode::Delete => egui::Key::Delete,
            // Punctuation
            KeyCode::Comma => egui::Key::Comma,
            KeyCode::Period => egui::Key::Period,
            KeyCode::Semicolon => egui::Key::Semicolon,
            KeyCode::Colon => egui::Key::Colon,
            KeyCode::OpenBracket => egui::Key::OpenBracket,
            KeyCode::CloseBracket => egui::Key::CloseBracket,
            KeyCode::Backslash => egui::Key::Backslash,
            KeyCode::Slash => egui::Key::Slash,
            KeyCode::Minus => egui::Key::Minus,
            KeyCode::Equals => egui::Key::Equals,
            KeyCode::Backtick => egui::Key::Backtick,
        }
    }

    /// Try to create from egui::Key
    pub fn from_egui(key: egui::Key) -> Option<Self> {
        Some(match key {
            // Letters
            egui::Key::A => KeyCode::A,
            egui::Key::B => KeyCode::B,
            egui::Key::C => KeyCode::C,
            egui::Key::D => KeyCode::D,
            egui::Key::E => KeyCode::E,
            egui::Key::F => KeyCode::F,
            egui::Key::G => KeyCode::G,
            egui::Key::H => KeyCode::H,
            egui::Key::I => KeyCode::I,
            egui::Key::J => KeyCode::J,
            egui::Key::K => KeyCode::K,
            egui::Key::L => KeyCode::L,
            egui::Key::M => KeyCode::M,
            egui::Key::N => KeyCode::N,
            egui::Key::O => KeyCode::O,
            egui::Key::P => KeyCode::P,
            egui::Key::Q => KeyCode::Q,
            egui::Key::R => KeyCode::R,
            egui::Key::S => KeyCode::S,
            egui::Key::T => KeyCode::T,
            egui::Key::U => KeyCode::U,
            egui::Key::V => KeyCode::V,
            egui::Key::W => KeyCode::W,
            egui::Key::X => KeyCode::X,
            egui::Key::Y => KeyCode::Y,
            egui::Key::Z => KeyCode::Z,
            // Numbers
            egui::Key::Num0 => KeyCode::Num0,
            egui::Key::Num1 => KeyCode::Num1,
            egui::Key::Num2 => KeyCode::Num2,
            egui::Key::Num3 => KeyCode::Num3,
            egui::Key::Num4 => KeyCode::Num4,
            egui::Key::Num5 => KeyCode::Num5,
            egui::Key::Num6 => KeyCode::Num6,
            egui::Key::Num7 => KeyCode::Num7,
            egui::Key::Num8 => KeyCode::Num8,
            egui::Key::Num9 => KeyCode::Num9,
            // Function keys
            egui::Key::F1 => KeyCode::F1,
            egui::Key::F2 => KeyCode::F2,
            egui::Key::F3 => KeyCode::F3,
            egui::Key::F4 => KeyCode::F4,
            egui::Key::F5 => KeyCode::F5,
            egui::Key::F6 => KeyCode::F6,
            egui::Key::F7 => KeyCode::F7,
            egui::Key::F8 => KeyCode::F8,
            egui::Key::F9 => KeyCode::F9,
            egui::Key::F10 => KeyCode::F10,
            egui::Key::F11 => KeyCode::F11,
            egui::Key::F12 => KeyCode::F12,
            // Special keys
            egui::Key::Escape => KeyCode::Escape,
            egui::Key::Tab => KeyCode::Tab,
            egui::Key::Backspace => KeyCode::Backspace,
            egui::Key::Enter => KeyCode::Enter,
            egui::Key::Space => KeyCode::Space,
            egui::Key::ArrowLeft => KeyCode::ArrowLeft,
            egui::Key::ArrowRight => KeyCode::ArrowRight,
            egui::Key::ArrowUp => KeyCode::ArrowUp,
            egui::Key::ArrowDown => KeyCode::ArrowDown,
            egui::Key::Home => KeyCode::Home,
            egui::Key::End => KeyCode::End,
            egui::Key::PageUp => KeyCode::PageUp,
            egui::Key::PageDown => KeyCode::PageDown,
            egui::Key::Insert => KeyCode::Insert,
            egui::Key::Delete => KeyCode::Delete,
            // Punctuation
            egui::Key::Comma => KeyCode::Comma,
            egui::Key::Period => KeyCode::Period,
            egui::Key::Semicolon => KeyCode::Semicolon,
            egui::Key::Colon => KeyCode::Colon,
            egui::Key::OpenBracket => KeyCode::OpenBracket,
            egui::Key::CloseBracket => KeyCode::CloseBracket,
            egui::Key::Backslash => KeyCode::Backslash,
            egui::Key::Slash => KeyCode::Slash,
            egui::Key::Minus => KeyCode::Minus,
            egui::Key::Equals => KeyCode::Equals,
            egui::Key::Backtick => KeyCode::Backtick,
            _ => return None,
        })
    }

    /// Get display string for the key
    pub fn display_string(&self) -> &'static str {
        match self {
            // Letters
            KeyCode::A => "A",
            KeyCode::B => "B",
            KeyCode::C => "C",
            KeyCode::D => "D",
            KeyCode::E => "E",
            KeyCode::F => "F",
            KeyCode::G => "G",
            KeyCode::H => "H",
            KeyCode::I => "I",
            KeyCode::J => "J",
            KeyCode::K => "K",
            KeyCode::L => "L",
            KeyCode::M => "M",
            KeyCode::N => "N",
            KeyCode::O => "O",
            KeyCode::P => "P",
            KeyCode::Q => "Q",
            KeyCode::R => "R",
            KeyCode::S => "S",
            KeyCode::T => "T",
            KeyCode::U => "U",
            KeyCode::V => "V",
            KeyCode::W => "W",
            KeyCode::X => "X",
            KeyCode::Y => "Y",
            KeyCode::Z => "Z",
            // Numbers
            KeyCode::Num0 => "0",
            KeyCode::Num1 => "1",
            KeyCode::Num2 => "2",
            KeyCode::Num3 => "3",
            KeyCode::Num4 => "4",
            KeyCode::Num5 => "5",
            KeyCode::Num6 => "6",
            KeyCode::Num7 => "7",
            KeyCode::Num8 => "8",
            KeyCode::Num9 => "9",
            // Function keys
            KeyCode::F1 => "F1",
            KeyCode::F2 => "F2",
            KeyCode::F3 => "F3",
            KeyCode::F4 => "F4",
            KeyCode::F5 => "F5",
            KeyCode::F6 => "F6",
            KeyCode::F7 => "F7",
            KeyCode::F8 => "F8",
            KeyCode::F9 => "F9",
            KeyCode::F10 => "F10",
            KeyCode::F11 => "F11",
            KeyCode::F12 => "F12",
            // Special keys
            KeyCode::Escape => "Esc",
            KeyCode::Tab => "Tab",
            KeyCode::Backspace => "Backspace",
            KeyCode::Enter => "Enter",
            KeyCode::Space => "Space",
            KeyCode::ArrowLeft => "←",
            KeyCode::ArrowRight => "→",
            KeyCode::ArrowUp => "↑",
            KeyCode::ArrowDown => "↓",
            KeyCode::Home => "Home",
            KeyCode::End => "End",
            KeyCode::PageUp => "PgUp",
            KeyCode::PageDown => "PgDn",
            KeyCode::Insert => "Ins",
            KeyCode::Delete => "Del",
            // Punctuation
            KeyCode::Comma => ",",
            KeyCode::Period => ".",
            KeyCode::Semicolon => ";",
            KeyCode::Colon => ":",
            KeyCode::OpenBracket => "[",
            KeyCode::CloseBracket => "]",
            KeyCode::Backslash => "\\",
            KeyCode::Slash => "/",
            KeyCode::Minus => "-",
            KeyCode::Equals => "=",
            KeyCode::Backtick => "`",
        }
    }
}

/// A keyboard shortcut binding with modifiers and key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    /// Modifier keys (Ctrl, Shift, Alt)
    pub modifiers: KeyModifiers,
    /// The main key
    pub key: KeyCode,
}

impl KeyBinding {
    /// Create a new key binding
    pub const fn new(modifiers: KeyModifiers, key: KeyCode) -> Self {
        Self { modifiers, key }
    }

    /// Check if this binding matches the current input state
    pub fn matches(&self, input: &egui::InputState) -> bool {
        let key = self.key.to_egui();

        // Check modifiers match exactly
        // For raw_ctrl, we check the physical Ctrl key directly, not Command
        let mods_match = if self.modifiers.raw_ctrl {
            // Raw Ctrl mode: check physical Ctrl key and ensure Command/other modifiers are not pressed
            input.modifiers.ctrl
                && !input.modifiers.command
                && input.modifiers.shift == self.modifiers.shift
                && input.modifiers.alt == self.modifiers.alt
        } else {
            // Normal mode: check Command (Cmd on macOS, Ctrl on others)
            input.modifiers.command == self.modifiers.ctrl
                && input.modifiers.shift == self.modifiers.shift
                && input.modifiers.alt == self.modifiers.alt
        };

        mods_match && input.key_pressed(key)
    }

    /// Get the display string for this binding (e.g., "Ctrl+S")
    pub fn display_string(&self) -> String {
        let mods = self.modifiers.display_string();
        let key = self.key.display_string();
        if mods.is_empty() {
            key.to_string()
        } else {
            format!("{}+{}", mods, key)
        }
    }

    /// Returns `true` if this binding represents a real shortcut (has modifiers).
    /// Bindings with no modifiers and a generic key are treated as palette-only.
    pub fn has_modifiers(&self) -> bool {
        self.modifiers.ctrl || self.modifiers.shift || self.modifiers.alt || self.modifiers.raw_ctrl
    }
}

/// Command identifier for keyboard shortcuts.
///
/// This enum identifies all commands that can be bound to keyboard shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutCommand {
    // File operations
    Save,
    SaveAs,
    Open,
    New,
    NewTab,
    CloseTab,
    OpenWorkspace,
    CloseWorkspace,
    // Navigation
    NextTab,
    PrevTab,
    GoToLine,
    QuickOpen,
    // View
    ToggleViewMode,
    CycleTheme,
    ToggleZenMode,
    ToggleFullscreen,
    ToggleOutline,
    ToggleFileTree,
    TogglePipeline,
    ToggleTerminal,
    ToggleProductivityHub,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    // Edit
    Undo,
    Redo,
    DeleteLine,
    DuplicateLine,
    MoveLineUp,
    MoveLineDown,
    SelectNextOccurrence,
    // Search
    Find,
    FindReplace,
    FindNext,
    FindPrev,
    SearchInFiles,
    // Formatting
    FormatBold,
    FormatItalic,
    FormatInlineCode,
    FormatCodeBlock,
    FormatLink,
    FormatImage,
    FormatBlockquote,
    FormatBulletList,
    FormatNumberedList,
    FormatHeading1,
    FormatHeading2,
    FormatHeading3,
    FormatHeading4,
    FormatHeading5,
    FormatHeading6,
    // Folding
    FoldAll,
    UnfoldAll,
    ToggleFoldAtCursor,
    // Other
    CommandPalette,
    OpenSettings,
    OpenAbout,
    ExportHtml,
    ExportPdf,
    /// Render the current Markdown to PDF and open it in an in-app viewer tab (same pipeline as Export PDF).
    PrintPreview,
    InsertToc,
    ToggleFrontmatter,
}

impl ShortcutCommand {
    /// Get all available commands
    pub fn all() -> &'static [ShortcutCommand] {
        use ShortcutCommand::*;
        &[
            // File operations
            Save,
            SaveAs,
            Open,
            New,
            NewTab,
            CloseTab,
            OpenWorkspace,
            CloseWorkspace,
            // Navigation
            NextTab,
            PrevTab,
            GoToLine,
            QuickOpen,
            // View
            ToggleViewMode,
            CycleTheme,
            ToggleZenMode,
            ToggleOutline,
            ToggleFileTree,
            TogglePipeline,
            ToggleTerminal,
            ToggleProductivityHub,
            ZoomIn,
            ZoomOut,
            ResetZoom,
            // Edit
            Undo,
            Redo,
            DeleteLine,
            DuplicateLine,
            MoveLineUp,
            MoveLineDown,
            SelectNextOccurrence,
            // Search
            Find,
            FindReplace,
            FindNext,
            FindPrev,
            SearchInFiles,
            // Formatting
            FormatBold,
            FormatItalic,
            FormatInlineCode,
            FormatCodeBlock,
            FormatLink,
            FormatImage,
            FormatBlockquote,
            FormatBulletList,
            FormatNumberedList,
            FormatHeading1,
            FormatHeading2,
            FormatHeading3,
            FormatHeading4,
            FormatHeading5,
            FormatHeading6,
            // Folding
            FoldAll,
            UnfoldAll,
            ToggleFoldAtCursor,
            // Other
            CommandPalette,
            OpenSettings,
            OpenAbout,
            ExportHtml,
            ExportPdf,
            PrintPreview,
            InsertToc,
            ToggleFrontmatter,
        ]
    }

    /// Get display name for the command
    pub fn display_name(&self) -> &'static str {
        match self {
            // File operations
            ShortcutCommand::Save => "Save",
            ShortcutCommand::SaveAs => "Save As",
            ShortcutCommand::Open => "Open File",
            ShortcutCommand::New => "New File",
            ShortcutCommand::NewTab => "New Tab",
            ShortcutCommand::CloseTab => "Close Tab",
            ShortcutCommand::OpenWorkspace => "Open Workspace",
            ShortcutCommand::CloseWorkspace => "Close Workspace",
            // Navigation
            ShortcutCommand::NextTab => "Next Tab",
            ShortcutCommand::PrevTab => "Previous Tab",
            ShortcutCommand::GoToLine => "Go to Line",
            ShortcutCommand::QuickOpen => "Quick Open",
            // View
            ShortcutCommand::ToggleViewMode => "Toggle View Mode",
            ShortcutCommand::CycleTheme => "Cycle Theme",
            ShortcutCommand::ToggleZenMode => "Toggle Zen Mode",
            ShortcutCommand::ToggleFullscreen => "Toggle Fullscreen",
            ShortcutCommand::ToggleOutline => "Toggle Outline",
            ShortcutCommand::ToggleFileTree => "Toggle File Tree",
            ShortcutCommand::TogglePipeline => "Toggle Pipeline",
            ShortcutCommand::ToggleTerminal => "Toggle Terminal",
            ShortcutCommand::ToggleProductivityHub => "Toggle Productivity Hub",
            ShortcutCommand::ZoomIn => "Zoom In",
            ShortcutCommand::ZoomOut => "Zoom Out",
            ShortcutCommand::ResetZoom => "Reset Zoom",
            // Edit
            ShortcutCommand::Undo => "Undo",
            ShortcutCommand::Redo => "Redo",
            ShortcutCommand::DeleteLine => "Delete Line",
            ShortcutCommand::DuplicateLine => "Duplicate Line",
            ShortcutCommand::MoveLineUp => "Move Line Up",
            ShortcutCommand::MoveLineDown => "Move Line Down",
            ShortcutCommand::SelectNextOccurrence => "Select Next Occurrence",
            // Search
            ShortcutCommand::Find => "Find",
            ShortcutCommand::FindReplace => "Find & Replace",
            ShortcutCommand::FindNext => "Find Next",
            ShortcutCommand::FindPrev => "Find Previous",
            ShortcutCommand::SearchInFiles => "Search in Files",
            // Formatting
            ShortcutCommand::FormatBold => "Bold",
            ShortcutCommand::FormatItalic => "Italic",
            ShortcutCommand::FormatInlineCode => "Inline Code",
            ShortcutCommand::FormatCodeBlock => "Code Block",
            ShortcutCommand::FormatLink => "Link",
            ShortcutCommand::FormatImage => "Image",
            ShortcutCommand::FormatBlockquote => "Blockquote",
            ShortcutCommand::FormatBulletList => "Bullet List",
            ShortcutCommand::FormatNumberedList => "Numbered List",
            ShortcutCommand::FormatHeading1 => "Heading 1",
            ShortcutCommand::FormatHeading2 => "Heading 2",
            ShortcutCommand::FormatHeading3 => "Heading 3",
            ShortcutCommand::FormatHeading4 => "Heading 4",
            ShortcutCommand::FormatHeading5 => "Heading 5",
            ShortcutCommand::FormatHeading6 => "Heading 6",
            // Folding
            ShortcutCommand::FoldAll => "Fold All",
            ShortcutCommand::UnfoldAll => "Unfold All",
            ShortcutCommand::ToggleFoldAtCursor => "Toggle Fold",
            // Other
            ShortcutCommand::CommandPalette => "Command Palette",
            ShortcutCommand::OpenSettings => "Open Settings",
            ShortcutCommand::OpenAbout => "Open About",
            ShortcutCommand::ExportHtml => "Export HTML",
            ShortcutCommand::ExportPdf => "Export PDF",
            ShortcutCommand::PrintPreview => "Print Preview",
            ShortcutCommand::InsertToc => "Insert/Update TOC",
            ShortcutCommand::ToggleFrontmatter => "Toggle Frontmatter Panel",
        }
    }

    /// Localized display name for UI surfaces (command palette, shortcut editor).
    pub fn display_name_localized(&self) -> String {
        match self {
            ShortcutCommand::Save => rust_i18n::t!("shortcuts.commands.save"),
            ShortcutCommand::SaveAs => rust_i18n::t!("shortcuts.commands.save_as"),
            ShortcutCommand::Open => rust_i18n::t!("shortcuts.commands.open"),
            ShortcutCommand::New => rust_i18n::t!("shortcuts.commands.new"),
            ShortcutCommand::NewTab => rust_i18n::t!("shortcuts.commands.new_tab"),
            ShortcutCommand::CloseTab => rust_i18n::t!("shortcuts.commands.close_tab"),
            ShortcutCommand::OpenWorkspace => rust_i18n::t!("shortcuts.commands.open_workspace"),
            ShortcutCommand::CloseWorkspace => rust_i18n::t!("shortcuts.commands.close_workspace"),
            ShortcutCommand::NextTab => rust_i18n::t!("shortcuts.commands.next_tab"),
            ShortcutCommand::PrevTab => rust_i18n::t!("shortcuts.commands.prev_tab"),
            ShortcutCommand::GoToLine => rust_i18n::t!("shortcuts.commands.go_to_line"),
            ShortcutCommand::QuickOpen => rust_i18n::t!("shortcuts.commands.quick_open"),
            ShortcutCommand::ToggleViewMode => rust_i18n::t!("shortcuts.commands.toggle_view_mode"),
            ShortcutCommand::CycleTheme => rust_i18n::t!("shortcuts.commands.cycle_theme"),
            ShortcutCommand::ToggleZenMode => rust_i18n::t!("shortcuts.commands.toggle_zen_mode"),
            ShortcutCommand::ToggleFullscreen => {
                rust_i18n::t!("shortcuts.commands.toggle_fullscreen")
            }
            ShortcutCommand::ToggleOutline => rust_i18n::t!("shortcuts.commands.toggle_outline"),
            ShortcutCommand::ToggleFileTree => rust_i18n::t!("shortcuts.commands.toggle_file_tree"),
            ShortcutCommand::TogglePipeline => rust_i18n::t!("shortcuts.commands.toggle_pipeline"),
            ShortcutCommand::ToggleTerminal => rust_i18n::t!("shortcuts.commands.toggle_terminal"),
            ShortcutCommand::ToggleProductivityHub => {
                rust_i18n::t!("shortcuts.commands.toggle_productivity_hub")
            }
            ShortcutCommand::ZoomIn => rust_i18n::t!("shortcuts.commands.zoom_in"),
            ShortcutCommand::ZoomOut => rust_i18n::t!("shortcuts.commands.zoom_out"),
            ShortcutCommand::ResetZoom => rust_i18n::t!("shortcuts.commands.reset_zoom"),
            ShortcutCommand::Undo => rust_i18n::t!("shortcuts.commands.undo"),
            ShortcutCommand::Redo => rust_i18n::t!("shortcuts.commands.redo"),
            ShortcutCommand::DeleteLine => rust_i18n::t!("shortcuts.commands.delete_line"),
            ShortcutCommand::DuplicateLine => rust_i18n::t!("shortcuts.commands.duplicate_line"),
            ShortcutCommand::MoveLineUp => rust_i18n::t!("shortcuts.commands.move_line_up"),
            ShortcutCommand::MoveLineDown => rust_i18n::t!("shortcuts.commands.move_line_down"),
            ShortcutCommand::SelectNextOccurrence => {
                rust_i18n::t!("shortcuts.commands.select_next_occurrence")
            }
            ShortcutCommand::Find => rust_i18n::t!("shortcuts.commands.find"),
            ShortcutCommand::FindReplace => rust_i18n::t!("shortcuts.commands.find_replace"),
            ShortcutCommand::FindNext => rust_i18n::t!("shortcuts.commands.find_next"),
            ShortcutCommand::FindPrev => rust_i18n::t!("shortcuts.commands.find_prev"),
            ShortcutCommand::SearchInFiles => rust_i18n::t!("shortcuts.commands.search_in_files"),
            ShortcutCommand::FormatBold => rust_i18n::t!("shortcuts.commands.bold"),
            ShortcutCommand::FormatItalic => rust_i18n::t!("shortcuts.commands.italic"),
            ShortcutCommand::FormatInlineCode => rust_i18n::t!("shortcuts.commands.inline_code"),
            ShortcutCommand::FormatCodeBlock => rust_i18n::t!("shortcuts.commands.code_block"),
            ShortcutCommand::FormatLink => rust_i18n::t!("shortcuts.commands.link"),
            ShortcutCommand::FormatImage => rust_i18n::t!("shortcuts.commands.image"),
            ShortcutCommand::FormatBlockquote => rust_i18n::t!("shortcuts.commands.blockquote"),
            ShortcutCommand::FormatBulletList => rust_i18n::t!("shortcuts.commands.bullet_list"),
            ShortcutCommand::FormatNumberedList => {
                rust_i18n::t!("shortcuts.commands.numbered_list")
            }
            ShortcutCommand::FormatHeading1 => rust_i18n::t!("shortcuts.commands.heading_1"),
            ShortcutCommand::FormatHeading2 => rust_i18n::t!("shortcuts.commands.heading_2"),
            ShortcutCommand::FormatHeading3 => rust_i18n::t!("shortcuts.commands.heading_3"),
            ShortcutCommand::FormatHeading4 => rust_i18n::t!("shortcuts.commands.heading_4"),
            ShortcutCommand::FormatHeading5 => rust_i18n::t!("shortcuts.commands.heading_5"),
            ShortcutCommand::FormatHeading6 => rust_i18n::t!("shortcuts.commands.heading_6"),
            ShortcutCommand::FoldAll => rust_i18n::t!("shortcuts.commands.fold_all"),
            ShortcutCommand::UnfoldAll => rust_i18n::t!("shortcuts.commands.unfold_all"),
            ShortcutCommand::ToggleFoldAtCursor => {
                rust_i18n::t!("shortcuts.commands.toggle_fold")
            }
            ShortcutCommand::CommandPalette => {
                rust_i18n::t!("shortcuts.commands.command_palette")
            }
            ShortcutCommand::OpenSettings => rust_i18n::t!("shortcuts.commands.open_settings"),
            ShortcutCommand::OpenAbout => rust_i18n::t!("shortcuts.commands.open_about"),
            ShortcutCommand::ExportHtml => rust_i18n::t!("shortcuts.commands.export_html"),
            ShortcutCommand::ExportPdf => rust_i18n::t!("shortcuts.commands.export_pdf"),
            ShortcutCommand::PrintPreview => rust_i18n::t!("shortcuts.commands.print_preview"),
            ShortcutCommand::InsertToc => rust_i18n::t!("shortcuts.commands.insert_toc"),
            ShortcutCommand::ToggleFrontmatter => {
                rust_i18n::t!("shortcuts.commands.toggle_frontmatter")
            }
        }
        .to_string()
    }

    /// Get the category for grouping in UI
    pub fn category(&self) -> &'static str {
        match self {
            ShortcutCommand::Save
            | ShortcutCommand::SaveAs
            | ShortcutCommand::Open
            | ShortcutCommand::New
            | ShortcutCommand::NewTab
            | ShortcutCommand::CloseTab
            | ShortcutCommand::OpenWorkspace
            | ShortcutCommand::CloseWorkspace => "File",

            ShortcutCommand::NextTab
            | ShortcutCommand::PrevTab
            | ShortcutCommand::GoToLine
            | ShortcutCommand::QuickOpen => "Navigation",

            ShortcutCommand::ToggleViewMode
            | ShortcutCommand::CycleTheme
            | ShortcutCommand::ToggleZenMode
            | ShortcutCommand::ToggleFullscreen
            | ShortcutCommand::ToggleOutline
            | ShortcutCommand::ToggleFileTree
            | ShortcutCommand::TogglePipeline
            | ShortcutCommand::ToggleTerminal
            | ShortcutCommand::ToggleProductivityHub
            | ShortcutCommand::ZoomIn
            | ShortcutCommand::ZoomOut
            | ShortcutCommand::ResetZoom => "View",

            ShortcutCommand::Undo
            | ShortcutCommand::Redo
            | ShortcutCommand::DeleteLine
            | ShortcutCommand::DuplicateLine
            | ShortcutCommand::MoveLineUp
            | ShortcutCommand::MoveLineDown
            | ShortcutCommand::SelectNextOccurrence => "Edit",

            ShortcutCommand::Find
            | ShortcutCommand::FindReplace
            | ShortcutCommand::FindNext
            | ShortcutCommand::FindPrev
            | ShortcutCommand::SearchInFiles => "Search",

            ShortcutCommand::FormatBold
            | ShortcutCommand::FormatItalic
            | ShortcutCommand::FormatInlineCode
            | ShortcutCommand::FormatCodeBlock
            | ShortcutCommand::FormatLink
            | ShortcutCommand::FormatImage
            | ShortcutCommand::FormatBlockquote
            | ShortcutCommand::FormatBulletList
            | ShortcutCommand::FormatNumberedList
            | ShortcutCommand::FormatHeading1
            | ShortcutCommand::FormatHeading2
            | ShortcutCommand::FormatHeading3
            | ShortcutCommand::FormatHeading4
            | ShortcutCommand::FormatHeading5
            | ShortcutCommand::FormatHeading6 => "Format",

            ShortcutCommand::FoldAll
            | ShortcutCommand::UnfoldAll
            | ShortcutCommand::ToggleFoldAtCursor => "Folding",

            ShortcutCommand::CommandPalette
            | ShortcutCommand::OpenSettings
            | ShortcutCommand::OpenAbout
            | ShortcutCommand::ExportHtml
            | ShortcutCommand::ExportPdf
            | ShortcutCommand::PrintPreview
            | ShortcutCommand::InsertToc
            | ShortcutCommand::ToggleFrontmatter => "Other",
        }
    }

    /// Localized label for the category used by the command palette.
    pub fn category_label(&self) -> String {
        match self.category() {
            "File" => rust_i18n::t!("command.category.file"),
            "Navigation" => rust_i18n::t!("command.category.navigation"),
            "View" => rust_i18n::t!("command.category.view"),
            "Search" => rust_i18n::t!("command.category.search"),
            "Edit" => rust_i18n::t!("command.category.edit"),
            "Format" => rust_i18n::t!("command.category.format"),
            "Folding" => rust_i18n::t!("command.category.folding"),
            _ => rust_i18n::t!("command.category.other"),
        }
        .to_string()
    }

    /// Get the default key binding for this command
    pub fn default_binding(&self) -> KeyBinding {
        use KeyCode::*;
        use KeyModifiers as M;
        match self {
            // File operations
            ShortcutCommand::Save => KeyBinding::new(M::ctrl(), S),
            ShortcutCommand::SaveAs => KeyBinding::new(M::ctrl_shift(), S),
            ShortcutCommand::Open => KeyBinding::new(M::ctrl(), O),
            ShortcutCommand::New => KeyBinding::new(M::ctrl(), N),
            ShortcutCommand::NewTab => KeyBinding::new(M::ctrl(), T),
            ShortcutCommand::CloseTab => KeyBinding::new(M::ctrl(), W),
            ShortcutCommand::OpenWorkspace => KeyBinding::new(M::none(), F12),
            ShortcutCommand::CloseWorkspace => KeyBinding::new(M::none(), F12),
            // Navigation
            ShortcutCommand::NextTab => KeyBinding::new(M::ctrl(), Tab),
            ShortcutCommand::PrevTab => KeyBinding::new(M::ctrl_shift(), Tab),
            ShortcutCommand::GoToLine => KeyBinding::new(M::ctrl(), G),
            ShortcutCommand::QuickOpen => KeyBinding::new(M::ctrl(), P),
            // View
            ShortcutCommand::ToggleViewMode => KeyBinding::new(M::ctrl(), E),
            ShortcutCommand::CycleTheme => KeyBinding::new(M::ctrl_shift(), T),
            ShortcutCommand::ToggleZenMode => KeyBinding::new(M::none(), F11),
            ShortcutCommand::ToggleFullscreen => KeyBinding::new(M::none(), F10),
            ShortcutCommand::ToggleOutline => KeyBinding::new(M::ctrl_shift(), O),
            ShortcutCommand::ToggleFileTree => KeyBinding::new(M::ctrl_shift(), E),
            ShortcutCommand::TogglePipeline => KeyBinding::new(M::ctrl_shift(), L),
            ShortcutCommand::ToggleTerminal => KeyBinding::new(M::ctrl(), Backtick),
            ShortcutCommand::ToggleProductivityHub => KeyBinding::new(M::ctrl_shift(), H),
            ShortcutCommand::ZoomIn => KeyBinding::new(M::ctrl(), Equals),
            ShortcutCommand::ZoomOut => KeyBinding::new(M::ctrl(), Minus),
            ShortcutCommand::ResetZoom => KeyBinding::new(M::ctrl(), Num0),
            // Edit
            ShortcutCommand::Undo => KeyBinding::new(M::ctrl(), Z),
            ShortcutCommand::Redo => KeyBinding::new(M::ctrl(), Y),
            ShortcutCommand::DeleteLine => KeyBinding::new(M::ctrl(), D),
            ShortcutCommand::DuplicateLine => KeyBinding::new(M::ctrl_shift(), D),
            ShortcutCommand::MoveLineUp => KeyBinding::new(M::alt(), ArrowUp),
            ShortcutCommand::MoveLineDown => KeyBinding::new(M::alt(), ArrowDown),
            ShortcutCommand::SelectNextOccurrence => KeyBinding::new(M::ctrl_shift(), G),
            // Search
            ShortcutCommand::Find => KeyBinding::new(M::ctrl(), F),
            ShortcutCommand::FindReplace => KeyBinding::new(M::ctrl(), H),
            ShortcutCommand::FindNext => KeyBinding::new(M::none(), F3),
            ShortcutCommand::FindPrev => KeyBinding::new(M::shift(), F3),
            ShortcutCommand::SearchInFiles => KeyBinding::new(M::ctrl_shift(), F),
            // Formatting
            ShortcutCommand::FormatBold => KeyBinding::new(M::ctrl(), B),
            ShortcutCommand::FormatItalic => KeyBinding::new(M::ctrl(), I),
            ShortcutCommand::FormatInlineCode => KeyBinding::new(M::ctrl_shift(), Backtick),
            ShortcutCommand::FormatCodeBlock => KeyBinding::new(M::ctrl_shift(), C),
            ShortcutCommand::FormatLink => KeyBinding::new(M::ctrl(), K),
            ShortcutCommand::FormatImage => KeyBinding::new(M::ctrl_shift(), K),
            ShortcutCommand::FormatBlockquote => KeyBinding::new(M::ctrl(), Q),
            ShortcutCommand::FormatBulletList => KeyBinding::new(M::ctrl_shift(), B),
            ShortcutCommand::FormatNumberedList => KeyBinding::new(M::ctrl_shift(), N),
            ShortcutCommand::FormatHeading1 => KeyBinding::new(M::ctrl(), Num1),
            ShortcutCommand::FormatHeading2 => KeyBinding::new(M::ctrl(), Num2),
            ShortcutCommand::FormatHeading3 => KeyBinding::new(M::ctrl(), Num3),
            ShortcutCommand::FormatHeading4 => KeyBinding::new(M::ctrl(), Num4),
            ShortcutCommand::FormatHeading5 => KeyBinding::new(M::ctrl(), Num5),
            ShortcutCommand::FormatHeading6 => KeyBinding::new(M::ctrl(), Num6),
            // Folding
            ShortcutCommand::FoldAll => KeyBinding::new(M::ctrl_shift(), OpenBracket),
            ShortcutCommand::UnfoldAll => KeyBinding::new(M::ctrl_shift(), CloseBracket),
            ShortcutCommand::ToggleFoldAtCursor => KeyBinding::new(M::ctrl_shift(), Period),
            // Other
            ShortcutCommand::CommandPalette => KeyBinding::new(M::alt(), Space),
            ShortcutCommand::OpenSettings => KeyBinding::new(M::ctrl(), Comma),
            ShortcutCommand::OpenAbout => KeyBinding::new(M::none(), F1),
            ShortcutCommand::ExportHtml => KeyBinding::new(M::ctrl_shift(), X),
            ShortcutCommand::ExportPdf => KeyBinding::new(M::ctrl_shift(), P),
            ShortcutCommand::PrintPreview => KeyBinding::new(M::ctrl_alt(), P),
            ShortcutCommand::InsertToc => KeyBinding::new(M::ctrl_shift(), U),
            ShortcutCommand::ToggleFrontmatter => KeyBinding::new(M::ctrl_shift(), M),
        }
    }
}

/// Keyboard shortcuts configuration.
///
/// Maps commands to their key bindings. Uses a HashMap for flexible storage
/// while providing easy access methods.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardShortcuts {
    /// Custom bindings that override defaults (command -> binding)
    bindings: std::collections::HashMap<ShortcutCommand, KeyBinding>,
}

impl Default for KeyboardShortcuts {
    fn default() -> Self {
        Self {
            bindings: std::collections::HashMap::new(),
        }
    }
}

impl KeyboardShortcuts {
    /// Get the binding for a command (custom or default)
    pub fn get(&self, command: ShortcutCommand) -> KeyBinding {
        self.bindings
            .get(&command)
            .copied()
            .unwrap_or_else(|| command.default_binding())
    }

    /// Set a custom binding for a command
    pub fn set(&mut self, command: ShortcutCommand, binding: KeyBinding) {
        self.bindings.insert(command, binding);
    }

    /// Reset a command to its default binding
    pub fn reset(&mut self, command: ShortcutCommand) {
        self.bindings.remove(&command);
    }

    /// Reset all commands to default bindings
    pub fn reset_all(&mut self) {
        self.bindings.clear();
    }

    /// Check if a command has a custom binding
    pub fn is_custom(&self, command: ShortcutCommand) -> bool {
        self.bindings.contains_key(&command)
    }

    /// Find which command uses a given binding, if any
    pub fn find_conflict(
        &self,
        binding: &KeyBinding,
        exclude: Option<ShortcutCommand>,
    ) -> Option<ShortcutCommand> {
        for cmd in ShortcutCommand::all() {
            if exclude == Some(*cmd) {
                continue;
            }
            if self.get(*cmd) == *binding {
                return Some(*cmd);
            }
        }
        None
    }

    /// Get all commands grouped by category
    pub fn commands_by_category() -> Vec<(&'static str, Vec<ShortcutCommand>)> {
        let categories = [
            "File",
            "Navigation",
            "View",
            "Edit",
            "Search",
            "Format",
            "Folding",
            "Other",
        ];
        categories
            .iter()
            .map(|&cat| {
                let cmds: Vec<_> = ShortcutCommand::all()
                    .iter()
                    .filter(|cmd| cmd.category() == cat)
                    .copied()
                    .collect();
                (cat, cmds)
            })
            .filter(|(_, cmds)| !cmds.is_empty())
            .collect()
    }
}
