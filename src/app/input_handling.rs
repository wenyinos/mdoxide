//! Input handling for the MDOxide application.
//!
//! This module contains pre-render input consumption: undo/redo key interception,
//! move-line key consumption, and smart paste.

use super::helpers::modifier_symbol;
use super::MDOxideApp;
use eframe::egui;
use log::{debug, warn};
use rust_i18n::t;

impl MDOxideApp {
    /// Consume undo/redo keyboard events BEFORE rendering.
    ///
    /// This MUST be called before render_ui() to prevent egui's TextEdit from
    /// processing Ctrl+Z/Y with its built-in undo functionality. TextEdit has
    /// internal undo that would conflict with our custom undo system.
    ///
    /// By consuming these keys before the TextEdit is rendered, we ensure only
    /// our undo system handles the events.
    pub(crate) fn consume_undo_redo_keys(&mut self, ctx: &egui::Context) {
        // Skip if terminal has focus - let terminal handle all keyboard input
        if self.terminal_panel_state.terminal_has_focus {
            return;
        }

        // Ctrl/Cmd+V with an image-only clipboard: save into ./assets and insert markdown.
        let image_paste_pressed =
            ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::V));
        if image_paste_pressed && self.try_paste_clipboard_image() {
            ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::V);
            });
        }

        let consumed_action: Option<bool> = ctx.input_mut(|i| {
            // Cmd+Shift+Z (macOS) / Ctrl+Shift+Z (Win/Linux): Redo (check first since it's more specific)
            if i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            ) {
                debug!(
                    "Keyboard shortcut: {}+Shift+Z (Redo) - consumed before render",
                    modifier_symbol()
                );
                return Some(false); // false = redo
            }
            // Cmd+Z (macOS) / Ctrl+Z (Win/Linux): Undo
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z) {
                debug!(
                    "Keyboard shortcut: {}+Z (Undo) - consumed before render",
                    modifier_symbol()
                );
                return Some(true); // true = undo
            }
            // Cmd+Y (macOS) / Ctrl+Y (Win/Linux): Redo
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y) {
                debug!(
                    "Keyboard shortcut: {}+Y (Redo) - consumed before render",
                    modifier_symbol()
                );
                return Some(false); // false = redo
            }
            None
        });

        // Ctrl/Cmd+Shift+R: reload the active tab from disk.
        let reload = ctx.input_mut(|i| {
            i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::R,
            )
        });
        if reload {
            self.handle_reload_from_disk_request();
        }

        // Alt+Z toggles word wrap (consumed before any TextEdit sees it).
        let toggle_wrap = ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::Z));
        if toggle_wrap {
            self.state.settings.word_wrap = !self.state.settings.word_wrap;
            self.state.mark_settings_dirty();
            let time = self.get_app_time();
            let key = if self.state.settings.word_wrap {
                "notification.word_wrap_on"
            } else {
                "notification.word_wrap_off"
            };
            self.state.show_toast(t!(key).to_string(), time, 2.0);
        }

        // If undo/redo was consumed, handle it
        if let Some(is_undo) = consumed_action {
            if is_undo {
                self.handle_undo(ctx);
            } else {
                self.handle_redo(ctx);
            }
        }
    }

    /// Paste a clipboard image into `assets/` and insert markdown at the cursor.
    ///
    /// Returns true when an image was handled. Plain-text paste is left untouched.
    fn try_paste_clipboard_image(&mut self) -> bool {
        if self.terminal_panel_state.terminal_has_focus {
            return false;
        }
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return false;
        };
        if clipboard
            .get_text()
            .map(|text| !text.trim().is_empty())
            .unwrap_or(false)
        {
            return false;
        }
        let Ok(image) = clipboard.get_image() else {
            return false;
        };

        let Some(tab) = self.state.active_tab() else {
            return false;
        };
        let tab_id = tab.id;
        let Some(dir) = tab
            .path
            .as_ref()
            .and_then(|path| path.parent())
            .map(|path| path.to_path_buf())
        else {
            let time = self.get_app_time();
            self.state
                .show_toast(t!("image_paste.save_document_first").to_string(), time, 3.0);
            return true;
        };

        let assets = dir.join("assets");
        if let Err(error) = std::fs::create_dir_all(&assets) {
            self.state
                .show_error(format!("Failed to create assets directory: {error}"));
            return true;
        }

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        let mut index = 0usize;
        let filename = loop {
            let candidate = if index == 0 {
                format!("pasted-{stamp}.png")
            } else {
                format!("pasted-{stamp}-{index}.png")
            };
            if !assets.join(&candidate).exists() {
                break candidate;
            }
            index += 1;
        };
        let dest = assets.join(&filename);

        let width = image.width as u32;
        let height = image.height as u32;
        let Some(buffer) = image::RgbaImage::from_raw(width, height, image.bytes.into_owned())
        else {
            self.state
                .show_error("Clipboard image had invalid dimensions".to_string());
            return true;
        };
        if let Err(error) = buffer.save(&dest) {
            self.state
                .show_error(format!("Failed to save pasted image: {error}"));
            return true;
        }

        let markdown = format!("![](assets/{filename})");
        let Some(tab) = self.state.tab_by_id_mut(tab_id) else {
            return true;
        };
        let cursor = tab.cursors.primary().head;
        let char_count = tab.content.chars().count();
        let cursor = cursor.min(char_count);
        let byte = tab
            .content
            .char_indices()
            .nth(cursor)
            .map(|(byte, _)| byte)
            .unwrap_or(tab.content.len());
        let mut new_content = String::with_capacity(tab.content.len() + markdown.len());
        new_content.push_str(&tab.content[..byte]);
        new_content.push_str(&markdown);
        new_content.push_str(&tab.content[byte..]);
        tab.set_content(new_content);
        tab.set_cursor(cursor + markdown.chars().count());

        let time = self.get_app_time();
        self.state.show_toast(
            t!("image_paste.saved", name = filename).to_string(),
            time,
            2.5,
        );
        true
    }

    /// Filter out Event::Cut when nothing is selected to prevent egui bug.
    ///
    /// Consume the command palette shortcut (default Alt+Space) BEFORE render.
    ///
    /// On Windows, Alt+Space opens the system window menu. On some Linux WMs it
    /// opens the window actions menu. By consuming the key pre-render we prevent
    /// both the OS handler and egui TextEdit from seeing it.
    pub(crate) fn consume_command_palette_key(&mut self, ctx: &egui::Context) {
        if self.terminal_panel_state.terminal_has_focus {
            return;
        }

        let binding = self
            .state
            .settings
            .keyboard_shortcuts
            .get(crate::config::ShortcutCommand::CommandPalette);
        let egui_mods = binding.modifiers.to_egui();
        let egui_key = binding.key.to_egui();

        let consumed = ctx.input_mut(|i| i.consume_key(egui_mods, egui_key));
        if consumed {
            debug!("Command palette shortcut consumed before render");
            self.command_palette.toggle();
        }
    }

    /// Consume Alt+Arrow keys BEFORE render to prevent TextEdit from processing them.
    /// This must be called before the editor widget is rendered.
    /// Returns the direction to move (-1 for up, 1 for down) if a move was requested.
    pub(crate) fn consume_move_line_keys(&mut self, ctx: &egui::Context) -> Option<isize> {
        // Skip if terminal has focus - let terminal handle its own input
        if self.terminal_panel_state.terminal_has_focus {
            return None;
        }

        ctx.input_mut(|i| {
            // Alt+Up: Move line up
            if i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp) {
                debug!("Keyboard shortcut: Alt+Up (Move Line Up) - consumed before render");
                return Some(-1);
            }
            // Alt+Down: Move line down
            if i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown) {
                debug!("Keyboard shortcut: Alt+Down (Move Line Down) - consumed before render");
                return Some(1);
            }
            None
        })
    }

    // ΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇ
    // Smart Paste for Links and Images
    // ΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇΓöÇ

    /// Check if a string looks like a URL.
    ///
    /// Returns true for strings starting with common URL schemes:
    /// - `http://` or `https://`
    /// - Other schemes like `ftp://`, `file://`, etc.
    pub(crate) fn is_url(s: &str) -> bool {
        let s = s.trim();
        if s.is_empty() {
            return false;
        }

        // Check for common URL schemes
        if s.starts_with("http://") || s.starts_with("https://") {
            return true;
        }

        // Check for other valid URL schemes (alphanumeric + some chars, followed by ://)
        // Examples: ftp://, file://, mailto:, data:
        if let Some(colon_pos) = s.find(':') {
            let scheme = &s[..colon_pos];
            // Scheme must be alphanumeric or contain +, -, .
            // and must be followed by //
            if !scheme.is_empty()
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.')
                && scheme
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic())
                    .unwrap_or(false)
            {
                // Check for :// pattern. Use `str::get` (not direct slicing) because the
                // bytes after `colon_pos` can be the start of a multi-byte UTF-8 codepoint
                // when the user pastes mixed-script text such as `Hebrew: שלום עולם`.
                // Direct byte-slicing would panic on non-char-boundary indices and abort
                // the process in release builds (`panic = "abort"`).
                if s.get(colon_pos..colon_pos + 3) == Some("://") {
                    return true;
                }
            }
        }

        false
    }

    /// Check if a URL points to an image based on file extension.
    ///
    /// Checks for common image extensions: .png, .jpg, .jpeg, .gif, .webp, .svg, .bmp
    /// The check is case-insensitive and handles URLs with query strings.
    pub(crate) fn is_image_url(s: &str) -> bool {
        if !Self::is_url(s) {
            return false;
        }

        let s = s.trim();

        // Remove query string and fragment for extension check
        let path = s.split('?').next().unwrap_or(s);
        let path = path.split('#').next().unwrap_or(path);

        // Get the extension (case-insensitive)
        let path_lower = path.to_lowercase();

        path_lower.ends_with(".png")
            || path_lower.ends_with(".jpg")
            || path_lower.ends_with(".jpeg")
            || path_lower.ends_with(".gif")
            || path_lower.ends_with(".webp")
            || path_lower.ends_with(".svg")
            || path_lower.ends_with(".bmp")
            || path_lower.ends_with(".ico")
            || path_lower.ends_with(".tiff")
            || path_lower.ends_with(".tif")
    }

    /// Consume paste events BEFORE render to implement smart paste behavior.
    ///
    /// Smart paste transforms paste behavior based on context:
    /// - Pasting a URL with text selected: Creates markdown link `[selected](url)`
    /// - Pasting an image URL with no selection: Creates markdown image `![](url)`
    /// - Otherwise: Normal paste behavior
    ///
    /// Uses MDOxideEditor's selection state (which is authoritative) rather than
    /// tab.cursors which may be stale.
    ///
    /// Returns true if a paste event was consumed and handled with smart behavior.
    pub(crate) fn consume_smart_paste(&mut self, ctx: &egui::Context) -> bool {
        use crate::editor::get_mdoxide_editor_mut;

        if self.terminal_panel_state.terminal_has_focus
            && self.terminal_panel_state.renaming_index.is_none()
        {
            return false;
        }

        if self.state.active_tab().is_none() {
            return false;
        }

        // Fast-path scan: inspect input events first so frames without a
        // URL/image-URL paste event do zero content cloning or editor lookup.
        let candidate: Option<(usize, String, bool, bool)> = ctx.input(|input| {
            for (idx, event) in input.events.iter().enumerate() {
                if let egui::Event::Paste(pasted_text) = event {
                    let trimmed = pasted_text.trim();
                    let is_url = Self::is_url(trimmed);
                    let is_img = Self::is_image_url(trimmed);
                    if is_url || is_img {
                        return Some((idx, trimmed.to_string(), is_url, is_img));
                    }
                }
            }
            None
        });

        let Some((event_idx, trimmed_url, is_url, is_image_url)) = candidate else {
            return false;
        };

        let tab_id = self.state.active_tab().unwrap().id;

        // Query MDOxideEditor for authoritative selection state only when a
        // smart-paste candidate event is actually present.
        let editor_state: Option<(bool, String, usize, usize)> =
            get_mdoxide_editor_mut(ctx, tab_id, |editor| {
                let has_sel = editor.has_selection();
                let selected_text = if has_sel {
                    editor.selected_text()
                } else {
                    String::new()
                };
                let cursor = editor.cursor();
                (has_sel, selected_text, cursor.line, cursor.column)
            });

        let (has_selection, selected_text_from_editor, cursor_line, cursor_col) = match editor_state
        {
            Some(state) => state,
            None => {
                // No MDOxideEditor available - fall back to tab state
                let tab = self.state.active_tab().unwrap();
                (
                    false,
                    String::new(),
                    tab.cursor_position.0,
                    tab.cursor_position.1,
                )
            }
        };

        #[derive(Debug)]
        enum SmartPasteAction {
            /// Create markdown link: [selected_text](url)
            CreateLink { url: String, selected_text: String },
            /// Create markdown image: ![](url)
            CreateImage { url: String },
        }

        let action = if has_selection && !selected_text_from_editor.is_empty() && is_url {
            Some(SmartPasteAction::CreateLink {
                url: trimmed_url,
                selected_text: selected_text_from_editor,
            })
        } else if !has_selection && is_image_url {
            Some(SmartPasteAction::CreateImage { url: trimmed_url })
        } else {
            None
        };

        // If we found an action, consume the event and apply it
        if let Some(action) = action {
            // Remove the paste event to prevent MDOxideEditor from handling it
            ctx.input_mut(|input| {
                if event_idx < input.events.len() {
                    input.events.remove(event_idx);
                }
            });

            // Get mutable access to tab (compute byte offset on &tab.content)
            let tab = self.state.active_tab_mut().unwrap();
            let cursor_byte_pos =
                crate::string_utils::line_col_to_byte_offset(&tab.content, cursor_line, cursor_col);
            let old_cursor = tab.cursors.primary().head;

            match action {
                SmartPasteAction::CreateLink { url, selected_text } => {
                    // Find the selected text near the cursor position in content
                    let sel_bytes = selected_text.len();
                    let raw_start = cursor_byte_pos.saturating_sub(sel_bytes + 20);
                    let raw_end = (cursor_byte_pos + sel_bytes + 20).min(tab.content.len());
                    let search_start =
                        crate::string_utils::floor_char_boundary(&tab.content, raw_start);
                    let search_end = crate::string_utils::ceil_char_boundary(&tab.content, raw_end);
                    let found_offset = tab.content[search_start..search_end].find(&selected_text);

                    if let Some(found_offset) = found_offset {
                        let start_byte = search_start + found_offset;
                        let end_byte = start_byte + sel_bytes;
                        let old_content = tab.content.clone();

                        // Build markdown link: [selected_text](url)
                        let link = format!("[{}]({})", selected_text, url);
                        let link_len = link.chars().count();

                        // Replace selection with link
                        tab.apply_edit_range(start_byte..end_byte, &link);

                        // Position cursor after the link
                        let start_char = tab.content[..start_byte].chars().count();
                        let new_cursor_pos = start_char + link_len;
                        tab.pending_cursor_restore = Some(new_cursor_pos);
                        tab.cursors
                            .set_single(crate::state::Selection::cursor(new_cursor_pos));
                        tab.sync_cursor_from_primary();

                        // Record for undo
                        tab.record_edit(old_content, old_cursor);

                        debug!(
                            "Smart paste: Created link [{}]({}) at byte {}",
                            selected_text, url, start_byte
                        );
                    } else {
                        warn!(
                            "Smart paste: Could not find selected text '{}' near cursor",
                            selected_text
                        );
                    }
                }
                SmartPasteAction::CreateImage { url } => {
                    // Build markdown image: ![](url)
                    let image = format!("![]({})", url);
                    let image_len = image.chars().count();

                    // Insert at cursor byte position and record for undo
                    tab.insert_str_at_with_undo(cursor_byte_pos, &image, old_cursor);

                    // Position cursor after the image
                    let cursor_char_pos = tab.content[..cursor_byte_pos].chars().count();
                    let new_cursor_pos = cursor_char_pos + image_len;
                    tab.pending_cursor_restore = Some(new_cursor_pos);
                    tab.cursors
                        .set_single(crate::state::Selection::cursor(new_cursor_pos));
                    tab.sync_cursor_from_primary();

                    debug!(
                        "Smart paste: Created image ![](url) with url='{}' at line {} col {}",
                        url, cursor_line, cursor_col
                    );
                }
            }

            return true;
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_url_recognises_common_schemes() {
        assert!(MDOxideApp::is_url("http://example.com"));
        assert!(MDOxideApp::is_url("https://example.com/path?q=1#frag"));
        assert!(MDOxideApp::is_url("ftp://files.example.com"));
        assert!(MDOxideApp::is_url("file:///home/user/x.md"));
        assert!(MDOxideApp::is_url("  https://example.com  ")); // trims
    }

    #[test]
    fn is_url_rejects_non_urls() {
        assert!(!MDOxideApp::is_url(""));
        assert!(!MDOxideApp::is_url("just plain text"));
        assert!(!MDOxideApp::is_url("mailto:user@example.com")); // no `://`
        assert!(!MDOxideApp::is_url("foo:bar")); // no `://`
        assert!(!MDOxideApp::is_url("123://example.com")); // scheme must start alpha
    }

    /// Regression test for the v0.3.0 paste-crash:
    /// `is_url` on text whose first colon is followed by a multi-byte UTF-8
    /// codepoint (e.g. `Hebrew: שלום עולם`) used to panic with
    /// "byte index N is not a char boundary", aborting the process in a
    /// `panic = "abort"` release build (STATUS_STACK_BUFFER_OVERRUN).
    #[test]
    fn is_url_does_not_panic_on_mixed_script_text() {
        // Each of these previously panicked at `&s[colon_pos..colon_pos + 3]`
        // because the byte right after `:` was the start of a 2-/3-/4-byte UTF-8
        // codepoint, so `colon_pos + 3` landed mid-codepoint.
        assert!(!MDOxideApp::is_url("Hebrew: שלום עולם")); // 2-byte char after `:`
        assert!(!MDOxideApp::is_url("Bengali: আমি বাংলা")); // 3-byte char after `:`
        assert!(!MDOxideApp::is_url("Hindi: नमस्ते दुनिया")); // 3-byte char after `:`
        assert!(!MDOxideApp::is_url("Arabic: مرحبا بالعالم")); // 2-byte char after `:`
        assert!(!MDOxideApp::is_url("note: 你好")); // 3-byte CJK after `:`
        assert!(!MDOxideApp::is_url("emoji: 👨‍👩‍👧")); // 4-byte emoji after `:`
                                                   // Edge: single colon with nothing after
        assert!(!MDOxideApp::is_url("a:"));
        // Edge: short scheme-like prefix that ends mid-multi-byte char
        assert!(!MDOxideApp::is_url("a:ש"));
    }

    #[test]
    fn is_image_url_does_not_panic_on_mixed_script_text() {
        // is_image_url calls is_url first; the panic was reached via this path
        // (frame 21 in the v0.3.0-rc backtrace).
        assert!(!MDOxideApp::is_image_url("Hebrew: שלום עולם"));
        assert!(!MDOxideApp::is_image_url("emoji line 👨‍👩‍👧 here"));
    }

    #[test]
    fn is_image_url_recognises_image_extensions() {
        assert!(MDOxideApp::is_image_url("https://example.com/photo.png"));
        assert!(MDOxideApp::is_image_url("https://example.com/photo.JPG")); // case-insensitive
        assert!(MDOxideApp::is_image_url("https://example.com/x.gif?v=2"));
        assert!(MDOxideApp::is_image_url("https://example.com/x.webp#frag"));
        assert!(!MDOxideApp::is_image_url("https://example.com/page.html"));
        assert!(!MDOxideApp::is_image_url("not a url at all.png"));
    }
}
