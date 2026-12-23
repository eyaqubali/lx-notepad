use std::cell::{Cell, RefCell};

use gtk4::{gio, glib, pango};
use libadwaita as adw;
use sourceview5 as sv;
use sourceview5::prelude::*;

use crate::file_formats::{ExternalFileInfo, file_display_name};
use crate::text_stats::{DEFAULT_TAB_TITLE, LineEnding, TextStats, title_from_content};

/// Per-tab state owning the editor view, buffer, scroll container, tab widget, and DB link.
pub struct NoteTab {
    pub id: u64,
    pub note_id: Cell<Option<i64>>,
    pub view: sv::View,
    pub buffer: sv::Buffer,
    pub scrolled: gtk4::ScrolledWindow,
    pub page: adw::TabPage,
    pub header_box: gtk4::Box,
    pub pin_icon: gtk4::Image,
    pub file_badge: gtk4::Label,
    pub readonly_badge: gtk4::Label,
    pub dirty_dot: gtk4::Label,
    pub title_label: gtk4::Label,
    pub close_btn: gtk4::Button,
    pub sep_after: gtk4::Separator,
    pub drag_source: gtk4::DragSource,
    pub custom_title: RefCell<Option<String>>,
    pub tags: RefCell<String>,
    pub external_file: RefCell<Option<ExternalFileInfo>>,
    pub is_pinned: Cell<bool>,
    pub is_readonly: Cell<bool>,
    pub is_dirty: Cell<bool>,
    pub suppress_dirty: Cell<bool>,
    pub needs_db_save: Cell<bool>,
    pub stats: Cell<TextStats>,
    pub stats_generation: Cell<u64>,
    pub selection_generation: Cell<u64>,
    pub spell_generation: Cell<u64>,
    pub spell_tag: gtk4::TextTag,
    pub md_tags: crate::md_format::MdTags,
    pub pending_bold: std::rc::Rc<Cell<bool>>,
    pub pending_italic: std::rc::Rc<Cell<bool>>,
    pub preferred_line_ending: Cell<LineEnding>,
}

impl NoteTab {
    pub fn new(
        id: u64,
        tab_view: &adw::TabView,
        word_wrap: bool,
        show_line_numbers: bool,
        dark_mode: bool,
        editor_extra_menu: &gio::Menu,
    ) -> Self {
        let buffer = sv::Buffer::new(None);
        buffer.set_highlight_syntax(false);
        buffer.set_highlight_matching_brackets(false);
        buffer.set_implicit_trailing_newline(false);
        apply_scheme(&buffer, dark_mode);

        let spell_tag = buffer
            .create_tag(
                Some("progopad-spell-error"),
                &[("underline", &pango::Underline::Error)],
            )
            .expect("create spell tag");
        let md_tags = crate::md_format::MdTags::new(&buffer, dark_mode);

        let view = sv::View::with_buffer(&buffer);
        view.set_monospace(true);
        view.set_left_margin(20);
        view.set_right_margin(20);
        view.set_top_margin(14);
        view.set_bottom_margin(14);
        view.set_tab_width(4);
        view.set_auto_indent(true);
        view.set_show_line_numbers(show_line_numbers);
        view.set_extra_menu(Some(editor_extra_menu));
        view.set_wrap_mode(if word_wrap {
            gtk4::WrapMode::WordChar
        } else {
            gtk4::WrapMode::None
        });
        view.add_css_class("progopad-editor");

        let scrolled = gtk4::ScrolledWindow::builder()
            .hexpand(true)
            .vexpand(true)
            .overlay_scrolling(false)
            .child(&view)
            .build();
        scrolled.add_css_class("progopad-editor-scroll");

        let page = tab_view.append(&scrolled);
        page.set_title(DEFAULT_TAB_TITLE);

        // Custom crisp browser-style tab header widget.
        let header_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        header_box.add_css_class("progopad-tab");
        header_box.set_valign(gtk4::Align::End);
        header_box.set_tooltip_text(Some(DEFAULT_TAB_TITLE));

        let pin_icon = gtk4::Image::from_icon_name("view-pin-symbolic");
        pin_icon.set_pixel_size(13);
        pin_icon.add_css_class("progopad-pin-icon");
        pin_icon.set_visible(false);
        pin_icon.set_tooltip_text(Some("Pinned tab"));

        let file_badge = gtk4::Label::new(Some("DISK"));
        file_badge.add_css_class("progopad-file-badge");
        file_badge.set_valign(gtk4::Align::Center);
        file_badge.set_visible(false);
        file_badge.set_tooltip_text(Some("Unencrypted file on disk"));

        let readonly_badge = gtk4::Label::new(Some("RO"));
        readonly_badge.add_css_class("progopad-ro-badge");
        readonly_badge.set_valign(gtk4::Align::Center);
        readonly_badge.set_visible(false);
        readonly_badge.set_tooltip_text(Some("Read-only note"));

        let dirty_dot = gtk4::Label::new(Some("•"));
        dirty_dot.add_css_class("progopad-dirty-dot");
        dirty_dot.set_valign(gtk4::Align::Center);
        dirty_dot.set_visible(false);
        dirty_dot.set_tooltip_text(Some("Unsaved edits to disk file (saved in encrypted vault)"));

        let title_label = gtk4::Label::new(Some(DEFAULT_TAB_TITLE));
        title_label.add_css_class("progopad-tab-title");
        title_label.set_xalign(0.0);
        title_label.set_hexpand(true);
        title_label.set_ellipsize(pango::EllipsizeMode::End);
        title_label.set_max_width_chars(24);
        title_label.set_width_chars(14);

        let close_btn = gtk4::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Close tab (Ctrl+W)")
            .valign(gtk4::Align::Center)
            .focus_on_click(false)
            .build();
        close_btn.add_css_class("flat");
        close_btn.add_css_class("progopad-tab-close");

        header_box.append(&pin_icon);
        header_box.append(&file_badge);
        header_box.append(&readonly_badge);
        header_box.append(&title_label);
        header_box.append(&dirty_dot);
        header_box.append(&close_btn);

        let sep_after = gtk4::Separator::new(gtk4::Orientation::Vertical);
        sep_after.add_css_class("progopad-tab-sep");
        sep_after.set_valign(gtk4::Align::Center);

        // Configure drag-and-drop metadata for reordering (left button only).
        let drag_source = gtk4::DragSource::new();
        drag_source.set_button(gtk4::gdk::BUTTON_PRIMARY);
        drag_source.set_actions(gtk4::gdk::DragAction::MOVE);
        let tab_id_for_drag = id;
        drag_source.connect_prepare(move |_, _, _| {
            let value = glib::Value::from(tab_id_for_drag);
            Some(gtk4::gdk::ContentProvider::for_value(&value))
        });
        header_box.add_controller(drag_source.clone());

        Self {
            id,
            note_id: Cell::new(None),
            view,
            buffer,
            scrolled,
            page,
            header_box,
            pin_icon,
            file_badge,
            readonly_badge,
            dirty_dot,
            title_label,
            close_btn,
            sep_after,
            drag_source,
            custom_title: RefCell::new(None),
            tags: RefCell::new(String::new()),
            external_file: RefCell::new(None),
            is_pinned: Cell::new(false),
            is_readonly: Cell::new(false),
            is_dirty: Cell::new(false),
            suppress_dirty: Cell::new(false),
            needs_db_save: Cell::new(false),
            stats: Cell::new(TextStats::default()),
            stats_generation: Cell::new(0),
            selection_generation: Cell::new(0),
            spell_generation: Cell::new(0),
            spell_tag,
            md_tags,
            pending_bold: std::rc::Rc::new(Cell::new(false)),
            pending_italic: std::rc::Rc::new(Cell::new(false)),
            preferred_line_ending: Cell::new(LineEnding::Lf),
        }
    }

    pub fn full_text(&self) -> String {
        let start = self.buffer.start_iter();
        let end = self.buffer.end_iter();
        self.buffer.text(&start, &end, true).to_string()
    }

    pub fn cursor_offset(&self) -> i32 {
        self.buffer.iter_at_mark(&self.buffer.get_insert()).offset()
    }

    pub fn set_cursor_offset(&self, offset: i32) {
        let clamped = offset.clamp(0, self.buffer.char_count());
        let mut iter = self.buffer.iter_at_offset(clamped);
        self.buffer.place_cursor(&iter);
        self.view.scroll_to_iter(&mut iter, 0.1, false, 0.0, 0.25);
    }

    pub fn scroll_y(&self) -> f64 {
        self.scrolled.vadjustment().value()
    }

    pub fn set_scroll_y_deferred(&self, y: f64) {
        if y <= 0.0 {
            return;
        }
        let scroll = self.scrolled.clone();
        glib::idle_add_local_once(move || {
            let adj = scroll.vadjustment();
            let max = (adj.upper() - adj.page_size()).max(0.0);
            adj.set_value(y.clamp(0.0, max));
        });
    }

    /// Returns 1-indexed `(line, column)` at the insert cursor.
    pub fn cursor_position(&self) -> (i32, i32) {
        let iter = self.buffer.iter_at_mark(&self.buffer.get_insert());
        (iter.line() + 1, iter.line_offset() + 1)
    }

    /// Updates the tab title from custom title, external file name, or first line.
    pub fn refresh_title(&self) {
        if let Some(custom) = self.custom_title.borrow().as_ref() {
            self.page.set_title(custom);
            self.title_label.set_text(custom);
            let tooltip = if let Some(info) = self.external_file.borrow().as_ref() {
                format!("{custom}\n{} (unencrypted)", info.path.display())
            } else {
                custom.clone()
            };
            self.header_box.set_tooltip_text(Some(&tooltip));
            return;
        }
        if let Some(info) = self.external_file.borrow().as_ref() {
            let name = file_display_name(&info.path);
            let tooltip = format!("{} (unencrypted)", info.path.display());
            self.page.set_title(&name);
            self.title_label.set_text(&name);
            self.header_box.set_tooltip_text(Some(&tooltip));
            return;
        }
        let title = first_line_preview(&self.buffer);
        self.page.set_title(&title);
        self.title_label.set_text(&title);
        self.header_box.set_tooltip_text(Some(&title));
    }

    pub fn set_custom_title(&self, title: Option<String>) {
        let normalized = title.and_then(|t| {
            let trimmed = t.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        });
        *self.custom_title.borrow_mut() = normalized;
        self.needs_db_save.set(true);
        self.refresh_title();
    }

    pub fn set_external_file(&self, info: Option<ExternalFileInfo>) {
        let is_external = info.is_some();
        *self.external_file.borrow_mut() = info;
        self.file_badge.set_visible(is_external);
        if is_external {
            *self.custom_title.borrow_mut() = None;
        }
        self.set_dirty(false);
        self.refresh_title();
    }

    pub fn set_dirty(&self, dirty: bool) {
        self.is_dirty.set(dirty);
        let show = dirty && self.external_file.borrow().is_some();
        self.dirty_dot.set_visible(show);
    }

    /// Replaces the entire buffer contents without marking dirty and resets undo history.
    pub fn load_text_clean(&self, text: &str) {
        self.suppress_dirty.set(true);
        self.buffer.begin_irreversible_action();
        self.buffer.set_text(text);
        self.buffer.end_irreversible_action();
        let start = self.buffer.start_iter();
        self.buffer.place_cursor(&start);
        self.suppress_dirty.set(false);
        self.set_dirty(false);
        self.refresh_markdown_styles();
    }

    /// Wipes editor text and undo history when locking the vault.
    pub fn clear_for_lock(&self) {
        self.suppress_dirty.set(true);
        self.md_tags.clear(&self.buffer);
        self.buffer.begin_irreversible_action();
        self.buffer.set_text("");
        self.buffer.end_irreversible_action();
        self.suppress_dirty.set(false);
        self.needs_db_save.set(false);
    }

    pub fn clear_spell_highlights(&self) {
        let start = self.buffer.start_iter();
        let end = self.buffer.end_iter();
        self.buffer.remove_tag(&self.spell_tag, &start, &end);
    }

    pub fn apply_spell_spans(&self, spans: &[(usize, usize)]) {
        self.clear_spell_highlights();
        for &(s, e) in spans {
            let start = self.buffer.iter_at_offset(s as i32);
            let end = self.buffer.iter_at_offset(e as i32);
            self.buffer.apply_tag(&self.spell_tag, &start, &end);
        }
    }

    pub fn current_title(&self) -> String {
        self.page.title().to_string()
    }

    /// Configures smooth drag preview and subtle fade state on the dragged tab.
    pub fn setup_drag_visuals(&self) {
        let header_weak = self.header_box.downgrade();
        self.drag_source.connect_drag_begin(move |source, _drag| {
            if let Some(header) = header_weak.upgrade() {
                let paintable = gtk4::WidgetPaintable::new(Some(&header));
                let w = header.width().max(1);
                let h = header.height().max(1);
                source.set_icon(Some(&paintable), w / 2, h / 2);
                header.add_css_class("dragging");
            }
        });
        let header_end = self.header_box.downgrade();
        self.drag_source.connect_drag_end(move |_, _, _| {
            if let Some(header) = header_end.upgrade() {
                header.remove_css_class("dragging");
            }
        });
        let header_cancel = self.header_box.downgrade();
        self.drag_source.connect_drag_cancel(move |_, _, _| {
            if let Some(header) = header_cancel.upgrade() {
                header.remove_css_class("dragging");
            }
            false
        });
    }

    pub fn set_drop_indicator(&self, side: Option<bool>) {
        // Some(true) = left edge (insert before), Some(false) = right edge (insert after), None = clear
        match side {
            Some(true) => {
                self.header_box.add_css_class("drop-left");
                self.header_box.remove_css_class("drop-right");
            }
            Some(false) => {
                self.header_box.add_css_class("drop-right");
                self.header_box.remove_css_class("drop-left");
            }
            None => {
                self.header_box.remove_css_class("drop-left");
                self.header_box.remove_css_class("drop-right");
            }
        }
    }

    /// Enables tab drag-to-reorder only when multiple tabs exist, so holding a single
    /// tab falls through cleanly to move the whole window.
    pub fn set_drag_reorder_enabled(&self, enabled: bool) {
        self.drag_source.set_actions(if enabled {
            gtk4::gdk::DragAction::MOVE
        } else {
            gtk4::gdk::DragAction::empty()
        });
    }

    pub fn set_active(&self, active: bool) {
        if active {
            self.header_box.add_css_class("active");
        } else {
            self.header_box.remove_css_class("active");
        }
    }

    pub fn apply_word_wrap(&self, enabled: bool) {
        self.view.set_wrap_mode(if enabled {
            gtk4::WrapMode::WordChar
        } else {
            gtk4::WrapMode::None
        });
    }

    pub fn apply_line_numbers(&self, enabled: bool) {
        self.view.set_show_line_numbers(enabled);
    }

    pub fn set_pinned(&self, pinned: bool) {
        self.is_pinned.set(pinned);
        self.pin_icon.set_visible(pinned);
        self.close_btn.set_visible(!pinned);
        if pinned {
            self.header_box.add_css_class("pinned");
        } else {
            self.header_box.remove_css_class("pinned");
        }
    }

    pub fn set_readonly(&self, readonly: bool) {
        self.is_readonly.set(readonly);
        self.readonly_badge.set_visible(readonly);
        self.view.set_editable(!readonly);
    }

    pub fn apply_tab_and_whitespace(&self, tab_width: u32, use_spaces: bool, show_whitespace: bool) {
        self.view.set_tab_width(tab_width);
        self.view.set_insert_spaces_instead_of_tabs(use_spaces);
        let drawer = self.view.space_drawer();
        if show_whitespace {
            drawer.set_types_for_locations(
                sv::SpaceLocationFlags::ALL,
                sv::SpaceTypeFlags::SPACE
                    | sv::SpaceTypeFlags::TAB
                    | sv::SpaceTypeFlags::NBSP
                    | sv::SpaceTypeFlags::NEWLINE,
            );
            drawer.set_enable_matrix(true);
        } else {
            drawer.set_enable_matrix(false);
        }
    }

    pub fn apply_color_scheme(&self, dark_mode: bool) {
        apply_scheme(&self.buffer, dark_mode);
        self.md_tags.update_theme(dark_mode);
    }

    pub fn refresh_markdown_styles(&self) {
        self.md_tags.apply(&self.buffer);
    }
}

/// Reads only up to the first non-empty line (bounded scan) for snappy title updates on huge files.
fn first_line_preview(buffer: &sv::Buffer) -> String {
    let line_count = buffer.line_count().min(64);
    for line_idx in 0..line_count {
        let Some(start) = buffer.iter_at_line(line_idx) else {
            break;
        };
        let mut end = start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        let max_offset = start.line_offset() + 256;
        if end.line_offset() > max_offset {
            end = start;
            end.forward_chars(256);
        }
        let slice = buffer.text(&start, &end, false);
        let derived = title_from_content(&slice);
        if derived != DEFAULT_TAB_TITLE {
            return derived;
        }
    }
    DEFAULT_TAB_TITLE.to_string()
}

fn apply_scheme(buffer: &sv::Buffer, dark_mode: bool) {
    let manager = sv::StyleSchemeManager::default();
    let candidates: &[&str] = if dark_mode {
        &["Adwaita-dark", "Yaru-dark", "classic-dark"]
    } else {
        &["Adwaita", "Yaru", "classic"]
    };
    for scheme_id in candidates {
        if let Some(scheme) = manager.scheme(scheme_id) {
            buffer.set_style_scheme(Some(&scheme));
            return;
        }
    }
}
