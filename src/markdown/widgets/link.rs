//! Link data model and interactive rendered link widget.

use super::WidgetColors;
use crate::config::Theme;
use eframe::egui::{self, Color32, FontId, RichText, TextEdit, Ui};
use rust_i18n::t;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

// ─────────────────────────────────────────────────────────────────────────────
// Link Data (Simple)
// ─────────────────────────────────────────────────────────────────────────────

/// Data for a link - just stores the URL and title for markdown generation.
#[derive(Debug, Clone)]
pub struct LinkData {
    /// The display text of the link
    pub text: String,
    /// The URL destination
    pub url: String,
    /// Optional title attribute
    pub title: String,
}

impl LinkData {
    /// Create a new link with the given text and URL.
    pub fn new(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            url: url.into(),
            title: String::new(),
        }
    }

    /// Create a new link with a title.
    pub fn with_title(
        text: impl Into<String>,
        url: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self {
            text: text.into(),
            url: url.into(),
            title: title.into(),
        }
    }

    /// Generate the markdown syntax for this link.
    pub fn to_markdown(&self) -> String {
        if self.title.is_empty() {
            format!("[{}]({})", self.text, self.url)
        } else {
            format!("[{}]({} \"{}\")", self.text, self.url, self.title)
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Rendered Link Widget
// ─────────────────────────────────────────────────────────────────────────────

/// State for a rendered link widget.
/// Tracks whether the popup is open and temporary edit values.
#[derive(Debug, Clone)]
pub struct RenderedLinkState {
    /// Whether the edit popup is currently open
    pub popup_open: bool,
    /// Temporary display text while editing (before committing)
    pub edit_text: String,
    /// Temporary URL while editing (before committing)
    pub edit_url: String,
    /// Original text (for change detection)
    original_text: String,
    /// Original URL (for change detection)
    original_url: String,
    /// Whether this is an autolink (bare URL where text == url)
    is_autolink: bool,
}

impl RenderedLinkState {
    /// Create a new link state with the given text and URL.
    pub fn new(text: impl Into<String>, url: impl Into<String>) -> Self {
        let text = text.into();
        let url = url.into();
        let is_autolink = text == url;
        Self {
            popup_open: false,
            edit_text: text.clone(),
            edit_url: url.clone(),
            original_text: text,
            original_url: url,
            is_autolink,
        }
    }

    /// Check if this is an autolink (bare URL in source).
    /// For autolinks, only the URL can be edited - there's no separate text.
    pub fn is_autolink(&self) -> bool {
        self.is_autolink
    }

    /// Check if the link has been modified.
    pub fn is_modified(&self) -> bool {
        if self.is_autolink {
            // For autolinks, only URL changes matter
            self.edit_url != self.original_url
        } else {
            self.edit_text != self.original_text || self.edit_url != self.original_url
        }
    }

    /// Commit changes - update original values to match edits.
    pub fn commit(&mut self) {
        if self.is_autolink {
            // For autolinks, keep text in sync with URL
            self.edit_text = self.edit_url.clone();
            self.original_text = self.edit_url.clone();
        } else {
            self.original_text = self.edit_text.clone();
        }
        self.original_url = self.edit_url.clone();
    }

    /// Reset edits to original values (cancel).
    pub fn reset(&mut self) {
        self.edit_text = self.original_text.clone();
        self.edit_url = self.original_url.clone();
    }
}

/// Output from the RenderedLinkWidget.
#[derive(Debug, Clone)]
pub struct RenderedLinkOutput {
    /// Whether the content was modified and committed
    pub changed: bool,
    /// The new display text
    pub text: String,
    /// The new URL
    pub url: String,
    /// The markdown representation (or just URL for autolinks)
    pub markdown: String,
    /// Whether this is an autolink (bare URL, no separate text)
    pub is_autolink: bool,
    /// Whether this link consumed a click event (prevents parent from entering edit mode)
    pub click_consumed: bool,
    /// Whether the user asked to remove the link markup (keep the text).
    pub unlink: bool,
}

thread_local! {
    /// Directory of the document currently being rendered, used to resolve local links.
    static LINK_BASE_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Set the directory used to resolve relative links in the rendered preview.
pub(crate) fn set_link_base_dir(dir: Option<PathBuf>) {
    LINK_BASE_DIR.with(|slot| *slot.borrow_mut() = dir);
}

/// Open a link target: http(s) in the browser, local paths in the file manager.
fn open_link_target(url: &str) -> Result<(), String> {
    if url.starts_with("http://") || url.starts_with("https://") {
        return open::that(url).map_err(|error| error.to_string());
    }

    let raw = url.split('#').next().unwrap_or(url);
    let path = Path::new(raw);
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        LINK_BASE_DIR.with(|slot| {
            slot.borrow()
                .as_ref()
                .map(|base| base.join(path))
                .unwrap_or_else(|| path.to_path_buf())
        })
    };

    if resolved.is_dir() {
        return open::that(&resolved).map_err(|error| error.to_string());
    }
    if resolved.is_file() {
        if let Some(parent) = resolved.parent() {
            return open::that(parent).map_err(|error| error.to_string());
        }
    }
    Err(format!("Local link not found: {}", resolved.display()))
}

/// A rendered link widget with hover menu for editing.
///
/// This widget provides:
/// - View mode: Styled link text (non-clickable) with hover settings icon
/// - Edit popup: Fields for display text and URL, plus Open/Copy/Done buttons
/// - Automatic markdown synchronization
///
/// # Example
///
/// ```ignore
/// let mut state = RenderedLinkState::new("Example", "https://example.com");
///
/// let output = RenderedLinkWidget::new(&mut state, "Example Link")
///     .font_size(14.0)
///     .show(ui);
///
/// if output.changed {
///     // Update markdown source with output.text and output.url
/// }
/// ```
pub struct RenderedLinkWidget<'a> {
    /// The link state
    state: &'a mut RenderedLinkState,
    /// The title attribute (for tooltip)
    title: String,
    /// Font size for the link text
    font_size: f32,
    /// Colors for styling
    colors: Option<WidgetColors>,
    /// Unique ID for this link
    id: Option<egui::Id>,
}

impl<'a> RenderedLinkWidget<'a> {
    /// Create a new rendered link widget.
    pub fn new(state: &'a mut RenderedLinkState, title: impl Into<String>) -> Self {
        Self {
            state,
            title: title.into(),
            font_size: 14.0,
            colors: None,
            id: None,
        }
    }

    /// Set the font size.
    #[must_use]
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = size;
        self
    }

    /// Set the widget colors.
    #[must_use]
    pub fn colors(mut self, colors: WidgetColors) -> Self {
        self.colors = Some(colors);
        self
    }

    /// Set a custom ID for the link.
    #[must_use]
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Show the link widget and return the output.
    pub fn show(self, ui: &mut Ui) -> RenderedLinkOutput {
        let colors = self
            .colors
            .unwrap_or_else(|| WidgetColors::resolved(ui, Theme::System));

        let link_id = self.id.expect("RenderedLinkWidget requires an explicit ID");

        // Track if we committed changes this frame
        let mut committed_changes = false;

        // Link color - use heading color as link color (blue-ish)
        let link_color = colors.heading;

        // Get dark mode for popup styling
        let is_dark = colors.text.r() > 128;

        // Render the link text with underline styling - clickable for interaction
        let link_response = ui.add(
            egui::Label::new(
                RichText::new(&self.state.edit_text)
                    .color(link_color)
                    .font(FontId::proportional(self.font_size))
                    .underline(),
            )
            .sense(egui::Sense::click()),
        );

        // Store rect before consuming response
        let link_rect = link_response.rect;

        // Show hand cursor on hover to indicate clickable link
        if link_response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        // Get pointer state for detecting Ctrl+Click
        // We need to check for primary button release while hovering and with modifiers
        let (primary_released, modifiers, pointer_pos) = ui.input(|i| {
            (
                i.pointer.primary_released(),
                i.modifiers,
                i.pointer.interact_pos(),
            )
        });

        // Check if pointer is over this link when released
        let clicked_on_link =
            primary_released && pointer_pos.map_or(false, |pos| link_rect.contains(pos));

        // Track whether we consumed a click (to prevent parent from entering edit mode)
        let mut click_consumed = false;

        // Handle click interactions
        // Check for middle-click first (always opens in browser)
        if link_response.middle_clicked() {
            click_consumed = true;
            if let Err(error) = open_link_target(&self.state.edit_url) {
                log::warn!("Failed to open link via middle-click: {}", error);
            } else {
                log::debug!("Opened link via middle-click: {}", self.state.edit_url);
            }
        } else if clicked_on_link {
            click_consumed = true;
            // Check if Ctrl/Cmd was held during the click
            let open_in_browser = modifiers.ctrl || modifiers.command;

            if open_in_browser {
                // Ctrl+Click / Cmd+Click: Open URL in default browser
                if let Err(error) = open_link_target(&self.state.edit_url) {
                    log::warn!("Failed to open link via Ctrl+Click: {}", error);
                } else {
                    log::debug!("Opened link via Ctrl+Click: {}", self.state.edit_url);
                }
            } else {
                // Regular click: Open edit popup
                self.state.popup_open = !self.state.popup_open;
            }
        }

        // Show tooltip with URL and interaction hint when hovering (if popup not open)
        if link_response.hovered() && !self.state.popup_open {
            let can_open = self.state.edit_url.starts_with("http://")
                || self.state.edit_url.starts_with("https://");
            let tooltip = if can_open {
                format!(
                    "{}\n\nClick to edit • Ctrl+Click to open in browser",
                    self.state.edit_url
                )
            } else {
                format!("{}\n\nClick to edit", self.state.edit_url)
            };
            link_response.on_hover_text(tooltip);
        }

        // Show link edit popup (egui 0.34 Popup API; local bool avoids borrow conflict with edit fields).
        let mut unlink_requested = false;
        let mut popup_open = self.state.popup_open;
        let was_popup_open = popup_open;
        if popup_open {
            let popup_id = link_id.with("popup");

            // Popup styling
            let popup_bg = if is_dark {
                egui::Color32::from_rgb(45, 50, 60)
            } else {
                egui::Color32::from_rgb(250, 250, 252)
            };

            let border_color = if is_dark {
                egui::Color32::from_rgb(70, 75, 85)
            } else {
                egui::Color32::from_rgb(180, 185, 195)
            };

            egui::Popup::new(popup_id, ui.ctx().clone(), link_rect, ui.layer_id())
                .open_bool(&mut popup_open)
                .align(egui::emath::RectAlign::TOP_START)
                .gap(4.0)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    egui::Frame::new()
                        .fill(popup_bg)
                        .stroke(egui::Stroke::new(1.0, border_color))
                        .inner_margin(egui::Margin::same(12))
                        .corner_radius(6)
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 2],
                            blur: 8,
                            spread: 0,
                            color: egui::Color32::from_black_alpha(40),
                        })
                        .show(ui, |ui| {
                            ui.set_min_width(280.0);

                            // Only show text field for markdown links (not autolinks)
                            if !self.state.is_autolink() {
                                // Display text field
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(t!("widgets.link.text_label").to_string())
                                            .color(colors.muted)
                                            .font(FontId::proportional(self.font_size * 0.9)),
                                    );
                                    ui.add_space(16.0);
                                    ui.add(
                                        TextEdit::singleline(&mut self.state.edit_text)
                                            .id(link_id.with("text_field"))
                                            .font(FontId::proportional(self.font_size))
                                            .text_color(colors.text)
                                            .desired_width(200.0),
                                    );
                                });

                                ui.add_space(8.0);
                            }

                            // URL field
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(t!("widgets.link.url_label").to_string())
                                        .color(colors.muted)
                                        .font(FontId::proportional(self.font_size * 0.9)),
                                );
                                ui.add_space(20.0);
                                ui.add(
                                    TextEdit::singleline(&mut self.state.edit_url)
                                        .id(link_id.with("url_field"))
                                        .font(FontId::monospace(self.font_size * 0.9))
                                        .text_color(colors.text)
                                        .desired_width(200.0),
                                );
                            });

                            ui.add_space(12.0);
                            ui.separator();
                            ui.add_space(8.0);

                            // Action buttons
                            ui.horizontal(|ui| {
                                // Open Link button
                                let can_open = self.state.edit_url.starts_with("http://")
                                    || self.state.edit_url.starts_with("https://");

                                let open_button = ui.add_enabled(
                                    can_open,
                                    egui::Button::new(t!("widgets.link.open").to_string()),
                                );

                                // Store clicked state before consuming response
                                let open_clicked = open_button.clicked();

                                // Show appropriate hover text
                                let hover_text = if can_open {
                                    "Open URL in browser"
                                } else {
                                    "Only http/https URLs can be opened"
                                };
                                open_button.on_hover_text(hover_text);

                                if open_clicked && can_open {
                                    if let Err(error) = open_link_target(&self.state.edit_url) {
                                        log::warn!("Failed to open link: {}", error);
                                    } else {
                                        log::debug!("Opened link: {}", self.state.edit_url);
                                    }
                                }

                                ui.add_space(4.0);

                                // Copy URL button
                                if ui
                                    .button(t!("widgets.link.copy").to_string())
                                    .on_hover_text(t!("widgets.link.copy_tooltip").to_string())
                                    .clicked()
                                {
                                    ui.ctx().copy_text(self.state.edit_url.clone());
                                    log::debug!("Copied URL to clipboard: {}", self.state.edit_url);
                                }

                                ui.add_space(4.0);

                                // Unlink: keep the visible text, drop the markup.
                                if ui
                                    .button(t!("widgets.link.unlink").to_string())
                                    .on_hover_text(t!("widgets.link.unlink_tooltip").to_string())
                                    .clicked()
                                {
                                    unlink_requested = true;
                                }
                            });
                        })
                });

            if unlink_requested {
                popup_open = false;
            }
            self.state.popup_open = popup_open;
            // Commit edits when the popup closes (click outside or Escape).
            if was_popup_open && !popup_open && self.state.is_modified() {
                self.state.commit();
                committed_changes = true;
            }
        }

        // Determine if we need to report changes
        let changed = committed_changes;
        let is_autolink = self.state.is_autolink();

        // Generate markdown - for autolinks, just return the URL (no markdown syntax)
        let markdown = if is_autolink {
            self.state.edit_url.clone()
        } else if self.title.is_empty() {
            format!("[{}]({})", self.state.edit_text, self.state.edit_url)
        } else {
            format!(
                "[{}]({} \"{}\")",
                self.state.edit_text, self.state.edit_url, self.title
            )
        };

        RenderedLinkOutput {
            changed,
            text: self.state.edit_text.clone(),
            url: self.state.edit_url.clone(),
            markdown,
            is_autolink,
            click_consumed,
            unlink: unlink_requested,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_link_data_new() {
        let link = LinkData::new("Click here", "https://example.com");
        assert_eq!(link.text, "Click here");
        assert_eq!(link.url, "https://example.com");
        assert!(link.title.is_empty());
    }

    #[test]
    fn test_link_data_with_title() {
        let link = LinkData::with_title("Click here", "https://example.com", "Example Site");
        assert_eq!(link.text, "Click here");
        assert_eq!(link.url, "https://example.com");
        assert_eq!(link.title, "Example Site");
    }

    #[test]
    fn test_link_data_to_markdown_simple() {
        let link = LinkData::new("Click here", "https://example.com");
        assert_eq!(link.to_markdown(), "[Click here](https://example.com)");
    }

    #[test]
    fn test_link_data_to_markdown_with_title() {
        let link = LinkData::with_title("Click here", "https://example.com", "Example Site");
        assert_eq!(
            link.to_markdown(),
            "[Click here](https://example.com \"Example Site\")"
        );
    }

    #[test]
    fn test_link_data_to_markdown_empty_text() {
        let link = LinkData::new("", "https://example.com");
        assert_eq!(link.to_markdown(), "[](https://example.com)");
    }

    #[test]
    fn test_rendered_link_state_new() {
        let state = RenderedLinkState::new("Click here", "https://example.com");
        assert_eq!(state.edit_text, "Click here");
        assert_eq!(state.edit_url, "https://example.com");
        assert!(!state.popup_open);
        assert!(!state.is_modified());
    }

    #[test]
    fn test_rendered_link_state_modification_detection() {
        let mut state = RenderedLinkState::new("Text", "https://example.com");
        assert!(!state.is_modified());

        state.edit_text = "New Text".to_string();
        assert!(state.is_modified());

        state.commit();
        assert!(!state.is_modified());
    }

    #[test]
    fn test_rendered_link_state_url_modification() {
        let mut state = RenderedLinkState::new("Text", "https://example.com");
        assert!(!state.is_modified());

        state.edit_url = "https://new-url.com".to_string();
        assert!(state.is_modified());
    }

    #[test]
    fn test_rendered_link_state_commit() {
        let mut state = RenderedLinkState::new("Original", "https://original.com");
        state.edit_text = "Modified".to_string();
        state.edit_url = "https://modified.com".to_string();

        assert!(state.is_modified());

        state.commit();

        assert!(!state.is_modified());
        assert_eq!(state.edit_text, "Modified");
        assert_eq!(state.edit_url, "https://modified.com");
    }

    #[test]
    fn test_rendered_link_state_reset() {
        let mut state = RenderedLinkState::new("Original", "https://original.com");
        state.edit_text = "Modified".to_string();
        state.edit_url = "https://modified.com".to_string();

        assert!(state.is_modified());

        state.reset();

        assert!(!state.is_modified());
        assert_eq!(state.edit_text, "Original");
        assert_eq!(state.edit_url, "https://original.com");
    }

    #[test]
    fn test_rendered_link_output_fields() {
        let output = RenderedLinkOutput {
            changed: true,
            text: "Link Text".to_string(),
            url: "https://example.com".to_string(),
            markdown: "[Link Text](https://example.com)".to_string(),
            is_autolink: false,
            click_consumed: false,
            unlink: false,
        };
        assert!(output.changed);
        assert_eq!(output.text, "Link Text");
        assert_eq!(output.url, "https://example.com");
        assert_eq!(output.markdown, "[Link Text](https://example.com)");
        assert!(!output.is_autolink);
    }

    #[test]
    fn test_rendered_link_output_autolink() {
        let output = RenderedLinkOutput {
            changed: true,
            text: "https://example.com".to_string(),
            url: "https://example.com".to_string(),
            markdown: "https://example.com".to_string(), // Just the URL for autolinks
            is_autolink: true,
            click_consumed: false,
            unlink: false,
        };
        assert!(output.is_autolink);
        // For autolinks, markdown is just the URL (no [text](url) syntax)
        assert_eq!(output.markdown, "https://example.com");
    }
}
