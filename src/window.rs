use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk4::{gdk, gio, glib};
use libadwaita as adw;

use crate::autolock;
use crate::crypto::{DbKey, VaultHeader};
use crate::editor_ops;
use crate::file_actions::{
    connect_file_drop, copy_tab_into_notes, open_external_path, prompt_save_tab_as, save_tab,
    show_open_file_dialog,
};
use crate::file_formats::ExternalFileInfo;
use crate::find_bar::{self, FindBar};
use crate::hardening::{HardeningStatus, app_data_dir, ensure_secure_dir};
use crate::keyring;
use crate::link_util;
use crate::notes_dialog::show_notes_list_dialog;
use crate::print_op::print_tab;
use crate::quick_switcher::show_quick_switcher;
use crate::settings_dialog::show_settings_dialog;
use crate::shortcuts_dialog::show_shortcuts_dialog;
use crate::smart_format::ListKind;
use crate::spellcheck;
use crate::storage::{EncryptedStore, ExternalRecordMeta, SessionTabSnapshot};
use crate::tab::NoteTab;
use crate::tab_context::{
    can_bulk_close_tabs, show_close_all_tabs_dialog, show_close_other_tabs_dialog,
    show_rename_dialog, show_tab_context_popover,
};
use crate::text_stats::{
    LineEnding, MAX_ZOOM_PERCENT, MIN_ZOOM_PERCENT, TextStats, ZOOM_STEP_PERCENT, clamp_zoom,
    compute_detailed_stats, compute_selection_counts, compute_stats, convert_line_endings,
    font_size_pt_for_zoom, format_byte_size, format_reading_time,
};
use crate::vault_ui;

const APP_ICON_PNG: &[u8] = include_bytes!("../data/icons/com.progomon.LxNotepad.png");
const STATS_ASYNC_THRESHOLD_CHARS: i32 = 16 * 1024;
const STATS_DEBOUNCE_MS: u32 = 80;
const AUTOSAVE_IDLE_MS: u64 = 500;
const AUTOSAVE_MAX_DELAY_MS: u64 = 2000;
const SPELL_DEBOUNCE_MS: u64 = 600;
const DEFAULT_IDLE_LOCK_SECS: u64 = 300;

thread_local! {
    static ACTIVE_WINDOW_STATE: RefCell<Option<Weak<WindowState>>> = const { RefCell::new(None) };
}

/// Opens paths in the running window if unlocked, or queues them until the vault is unlocked.
pub fn enqueue_or_open_paths(paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    ACTIVE_WINDOW_STATE.with(|slot| {
        if let Some(state) = slot.borrow().as_ref().and_then(Weak::upgrade) {
            if state.is_unlocked() {
                for p in paths {
                    open_external_path(&state, p.clone());
                }
            } else {
                state.pending_open_paths.borrow_mut().extend(paths.iter().cloned());
                state.show_toast("Unlock Lx Notepad to open the file.");
            }
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeChoice {
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub(crate) fn from_str(value: &str) -> Self {
        match value {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    fn to_color_scheme(self) -> adw::ColorScheme {
        match self {
            Self::System => adw::ColorScheme::Default,
            Self::Light => adw::ColorScheme::ForceLight,
            Self::Dark => adw::ColorScheme::ForceDark,
        }
    }
}

pub(crate) struct WindowState {
    pub(crate) window: adw::ApplicationWindow,
    toast_overlay: adw::ToastOverlay,
    root_stack: gtk4::Stack,
    pub(crate) vault_container: gtk4::Box,
    title_handle: gtk4::WindowHandle,
    menu_row: gtk4::Box,
    status_bar: gtk4::Box,
    exit_focus_btn: gtk4::Button,
    pub(crate) tab_view: adw::TabView,
    tabs_box: gtk4::Box,
    tabs_scroll: gtk4::ScrolledWindow,
    pub(crate) tabs: RefCell<Vec<Rc<NoteTab>>>,
    next_tab_id: Cell<u64>,
    pub(crate) find_bar: FindBar,
    // Security & encrypted storage
    data_dir: PathBuf,
    pub(crate) hardening: HardeningStatus,
    pub(crate) vault_header: RefCell<Option<VaultHeader>>,
    pub(crate) db_key: RefCell<Option<DbKey>>,
    pub(crate) store: RefCell<Option<EncryptedStore>>,
    pub(crate) pending_open_paths: RefCell<Vec<PathBuf>>,
    last_activity: Cell<Instant>,
    pub(crate) idle_lock_secs: Cell<u64>,
    pub(crate) clipboard_clear_secs: Cell<u64>,
    clipboard_clear_source: RefCell<Option<glib::SourceId>>,
    // Editor preferences
    zoom_percent: Cell<u32>,
    pub(crate) font_family: RefCell<String>,
    pub(crate) word_wrap: Cell<bool>,
    pub(crate) line_numbers: Cell<bool>,
    pub(crate) tab_width: Cell<u32>,
    pub(crate) insert_spaces: Cell<bool>,
    pub(crate) show_whitespace: Cell<bool>,
    pub(crate) auto_pair: Rc<Cell<bool>>,
    pub(crate) focus_mode: Cell<bool>,
    pub(crate) spell_check_enabled: Cell<bool>,
    pub(crate) theme_choice: Cell<ThemeChoice>,
    editor_css: gtk4::CssProvider,
    editor_extra_menu: gio::Menu,
    // Timers & background subscriptions
    pending_stats_source: RefCell<Option<glib::SourceId>>,
    pending_spell_source: RefCell<Option<glib::SourceId>>,
    autosave_debounce_source: RefCell<Option<glib::SourceId>>,
    autosave_first_dirty_at: Cell<Option<Instant>>,
    periodic_source: RefCell<Option<glib::SourceId>>,
    sigterm_source: RefCell<Option<glib::SourceId>>,
    dbus_subs: RefCell<Vec<gio::SignalSubscription>>,
    // Guard flags
    suppress_tab_close_db: Cell<bool>,
    // Status bar widgets
    pos_label: gtk4::Label,
    counts_btn: gtk4::Button,
    sel_sep: gtk4::Separator,
    sel_label: gtk4::Label,
    kind_label: gtk4::Label,
    zoom_btn: gtk4::Button,
    line_ending_btn: gtk4::Button,
    encoding_label: gtk4::Label,
    // Actions kept alive with the window
    pub(crate) wrap_action: gio::SimpleAction,
    pub(crate) line_numbers_action: gio::SimpleAction,
    pub(crate) theme_action: gio::SimpleAction,
    close_other_action: gio::SimpleAction,
    close_all_action: gio::SimpleAction,
    pub(crate) undo_action: gio::SimpleAction,
    pub(crate) redo_action: gio::SimpleAction,
    // Formatting toolbar live active-state refs
    fmt_heading_btn: gtk4::MenuButton,
    fmt_bold_btn: gtk4::Button,
    fmt_italic_btn: gtk4::Button,
}

impl WindowState {
    pub(crate) fn vault_path(&self) -> PathBuf {
        self.data_dir.join("vault.bin")
    }

    pub(crate) fn auto_key_path(&self) -> PathBuf {
        self.data_dir.join("auto_key.bin")
    }

    pub(crate) fn db_path(&self) -> PathBuf {
        self.data_dir.join("notes.db")
    }

    pub(crate) fn is_unlocked(&self) -> bool {
        self.store.borrow().is_some()
    }

    pub(crate) fn show_toast(&self, msg: &str) {
        let toast = adw::Toast::new(msg);
        toast.set_timeout(4);
        toast.set_priority(adw::ToastPriority::High);
        self.toast_overlay.add_toast(toast);
    }

    pub(crate) fn sync_undo_redo_actions(&self) {
        if !self.is_unlocked() {
            self.undo_action.set_enabled(false);
            self.redo_action.set_enabled(false);
            return;
        }
        if let Some(tab) = self.active_tab() {
            let editable = !tab.is_readonly.get();
            self.undo_action.set_enabled(editable && tab.buffer.can_undo());
            self.redo_action.set_enabled(editable && tab.buffer.can_redo());
        } else {
            self.undo_action.set_enabled(false);
            self.redo_action.set_enabled(false);
        }
    }

    pub(crate) fn note_user_activity(&self) {
        self.last_activity.set(Instant::now());
    }

    pub(crate) fn active_tab(&self) -> Option<Rc<NoteTab>> {
        let page = self.tab_view.selected_page()?;
        self.tab_for_page(&page)
    }

    pub(crate) fn tab_for_page(&self, page: &adw::TabPage) -> Option<Rc<NoteTab>> {
        self.tabs
            .borrow()
            .iter()
            .find(|t| &t.page == page)
            .cloned()
    }

    pub(crate) fn tab_by_id(&self, id: u64) -> Option<Rc<NoteTab>> {
        self.tabs.borrow().iter().find(|t| t.id == id).cloned()
    }

    fn is_dark(&self) -> bool {
        match self.theme_choice.get() {
            ThemeChoice::Light => false,
            ThemeChoice::Dark => true,
            ThemeChoice::System => adw::StyleManager::default().is_dark(),
        }
    }

    fn apply_theme(&self, choice: ThemeChoice) {
        self.theme_choice.set(choice);
        adw::StyleManager::default().set_color_scheme(choice.to_color_scheme());
        self.sync_theme_appearance();
        self.save_setting("theme", choice.as_str());
    }

    fn sync_theme_appearance(&self) {
        let dark = self.is_dark();
        if dark {
            self.window.remove_css_class("progopad-light");
            self.window.add_css_class("progopad-dark");
        } else {
            self.window.remove_css_class("progopad-dark");
            self.window.add_css_class("progopad-light");
        }
        for tab in self.tabs.borrow().iter() {
            tab.apply_color_scheme(dark);
        }
    }

    pub(crate) fn set_font_family(&self, family: &str) {
        *self.font_family.borrow_mut() = family.to_string();
        self.apply_editor_css();
        self.save_setting("font_family", family);
    }

    pub(crate) fn set_tab_width(&self, width: u32) {
        self.tab_width.set(width);
        self.save_setting("tab_width", &width.to_string());
        self.apply_tab_prefs_all();
    }

    pub(crate) fn set_insert_spaces(&self, use_spaces: bool) {
        self.insert_spaces.set(use_spaces);
        self.save_setting("insert_spaces", if use_spaces { "1" } else { "0" });
        self.apply_tab_prefs_all();
    }

    pub(crate) fn set_show_whitespace(&self, show: bool) {
        self.show_whitespace.set(show);
        self.save_setting("show_whitespace", if show { "1" } else { "0" });
        self.apply_tab_prefs_all();
    }

    pub(crate) fn set_auto_pair(&self, enabled: bool) {
        self.auto_pair.set(enabled);
        self.save_setting("auto_pair", if enabled { "1" } else { "0" });
    }

    fn apply_tab_prefs_all(&self) {
        let w = self.tab_width.get();
        let sp = self.insert_spaces.get();
        let ws = self.show_whitespace.get();
        for tab in self.tabs.borrow().iter() {
            tab.apply_tab_and_whitespace(w, sp, ws);
        }
    }

    pub(crate) fn toggle_focus_mode(&self) {
        let next = !self.focus_mode.get();
        self.focus_mode.set(next);
        self.title_handle.set_visible(!next);
        self.menu_row.set_visible(!next);
        self.status_bar.set_visible(!next);
        self.exit_focus_btn.set_visible(next);
        if next {
            self.find_bar.hide();
            self.show_toast("Focus mode on — press Esc or click Exit Focus to return.");
        }
    }

    pub(crate) fn toggle_pin_tab(self: &Rc<Self>, tab_id: u64) {
        let Some(tab) = self.tab_by_id(tab_id) else {
            return;
        };
        let next = !tab.is_pinned.get();
        tab.set_pinned(next);
        // Keep pinned tabs anchored together on the left.
        let mut tabs = self.tabs.borrow_mut();
        tabs.sort_by_key(|t| !t.is_pinned.get());
        for (i, t) in tabs.iter().enumerate() {
            self.tab_view.reorder_page(&t.page, i as i32);
        }
        drop(tabs);
        self.rebuild_tabs_box();
        self.schedule_autosave();
    }

    pub(crate) fn set_spell_check_enabled(&self, enabled: bool) {
        self.spell_check_enabled.set(enabled);
        self.save_setting("spell_check", if enabled { "1" } else { "0" });
        if !enabled {
            for tab in self.tabs.borrow().iter() {
                tab.clear_spell_highlights();
            }
        }
    }

    pub(crate) fn set_idle_lock_secs(&self, secs: u64) {
        self.idle_lock_secs.set(secs);
        self.save_setting("idle_lock_secs", &secs.to_string());
    }

    pub(crate) fn set_clipboard_clear_secs(&self, secs: u64) {
        self.clipboard_clear_secs.set(secs);
        self.save_setting("clipboard_clear_secs", &secs.to_string());
    }

    pub(crate) fn schedule_clipboard_clear(&self) {
        if let Some(old) = self.clipboard_clear_source.borrow_mut().take() {
            old.remove();
        }
        let secs = self.clipboard_clear_secs.get();
        if secs == 0 {
            return;
        }
        let source_id = glib::timeout_add_local_once(Duration::from_secs(secs), || {
            if let Some(display) = gdk::Display::default() {
                display.clipboard().set_text("");
            }
        });
        *self.clipboard_clear_source.borrow_mut() = Some(source_id);
    }

    fn save_setting(&self, key: &str, value: &str) {
        if let Some(store) = self.store.borrow().as_ref() {
            let _ = store.set_setting(key, value);
        }
    }

    fn apply_editor_css(&self) {
        let zoom = self.zoom_percent.get();
        let pt = font_size_pt_for_zoom(zoom);
        let family = self.font_family.borrow();
        let escaped = family.replace('"', "");
        let css = format!(
            "textview.progopad-editor {{ font-family: \"{escaped}\", monospace; font-size: {pt:.2}pt; }}"
        );
        self.editor_css.load_from_string(&css);
        self.zoom_btn.set_label(&format!("{zoom}%"));
    }

    pub(crate) fn update_status_cursor(&self, tab: &NoteTab) {
        let (line, col) = tab.cursor_position();
        self.pos_label.set_text(&format!("Ln {line}, Col {col}"));
        self.update_fmt_toolbar(tab);
    }

    pub(crate) fn update_fmt_toolbar(&self, tab: &NoteTab) {
        let st = tab.md_tags.active_state_at_cursor(&tab.buffer);
        let bold_active = st.bold || tab.pending_bold.get();
        let italic_active = st.italic || tab.pending_italic.get();
        let (h_label, h_active) = match st.heading {
            1 => ("H1", true),
            2 => ("H2", true),
            3 => ("H3", true),
            _ => ("NT", false),
        };
        self.fmt_heading_btn.set_label(h_label);
        if h_active {
            self.fmt_heading_btn.add_css_class("active");
        } else {
            self.fmt_heading_btn.remove_css_class("active");
        }
        if bold_active {
            self.fmt_bold_btn.add_css_class("active");
        } else {
            self.fmt_bold_btn.remove_css_class("active");
        }
        if italic_active {
            self.fmt_italic_btn.add_css_class("active");
        } else {
            self.fmt_italic_btn.remove_css_class("active");
        }
    }

    pub(crate) fn update_status_file_info(&self, tab: &NoteTab) {
        let ro_suffix = if tab.is_readonly.get() { " · Read-only" } else { "" };
        if let Some(info) = tab.external_file.borrow().as_ref() {
            self.kind_label
                .set_text(&format!("File · unencrypted{ro_suffix}"));
            self.kind_label
                .set_tooltip_text(Some(&info.path.display().to_string()));
            self.encoding_label.set_text(info.encoding.label());
        } else {
            self.kind_label
                .set_text(&format!("Plain text{ro_suffix}"));
            self.kind_label.set_tooltip_text(None);
            self.encoding_label.set_text("UTF-8");
        }
    }

    pub(crate) fn update_status_stats(&self, stats: TextStats) {
        let word_unit = if stats.words == 1 { "word" } else { "words" };
        let char_unit = if stats.chars == 1 { "char" } else { "chars" };
        self.counts_btn.set_label(&format!(
            "{} {word_unit}  ·  {} {char_unit}",
            stats.words, stats.chars
        ));
        self.line_ending_btn.set_label(stats.line_ending.label());
    }

    pub(crate) fn update_selection_display(&self, tab: &NoteTab) {
        let sel_gen = tab.selection_generation.get().wrapping_add(1);
        tab.selection_generation.set(sel_gen);

        if let Some((start, end)) = tab.buffer.selection_bounds() {
            let approx_chars = (end.offset() - start.offset()).abs();
            if approx_chars <= STATS_ASYNC_THRESHOLD_CHARS {
                let text = tab.buffer.text(&start, &end, true);
                let (words, chars) = compute_selection_counts(&text);
                self.sel_label
                    .set_text(&format!("{words}w, {chars}c selected"));
                self.sel_sep.set_visible(true);
                self.sel_label.set_visible(true);
            } else {
                let Some(tab_rc) = self.tab_by_id(tab.id) else {
                    return;
                };
                let text = tab.buffer.text(&start, &end, true).to_string();
                let label = self.sel_label.clone();
                let sep = self.sel_sep.clone();
                let tab_weak = Rc::downgrade(&tab_rc);
                glib::spawn_future_local(async move {
                    let result =
                        gio::spawn_blocking(move || compute_selection_counts(&text)).await;
                    if let (Ok((words, chars)), Some(tab_rc)) = (result, tab_weak.upgrade())
                        && tab_rc.selection_generation.get() == sel_gen
                        && tab_rc.buffer.has_selection()
                    {
                        label.set_text(&format!("{words}w, {chars}c selected"));
                        sep.set_visible(true);
                        label.set_visible(true);
                    }
                });
            }
        } else {
            self.sel_sep.set_visible(false);
            self.sel_label.set_visible(false);
        }
    }

    fn sync_tab_headers(&self) {
        let active_id = self.active_tab().map(|t| t.id);
        let tabs = self.tabs.borrow();
        let len = tabs.len();
        for (idx, tab) in tabs.iter().enumerate() {
            let is_active = Some(tab.id) == active_id;
            tab.set_active(is_active);
            let next_is_active = tabs.get(idx + 1).is_some_and(|n| Some(n.id) == active_id);
            let show_sep = idx + 1 < len && !is_active && !next_is_active;
            tab.sep_after.set_visible(show_sep);
        }
    }

    fn rebuild_tabs_box(&self) {
        while let Some(child) = self.tabs_box.first_child() {
            self.tabs_box.remove(&child);
        }
        let allow_bulk_close = can_bulk_close_tabs(self.tabs.borrow().len());
        for tab in self.tabs.borrow().iter() {
            tab.set_drag_reorder_enabled(allow_bulk_close);
            self.tabs_box.append(&tab.header_box);
            self.tabs_box.append(&tab.sep_after);
        }
        self.close_other_action.set_enabled(allow_bulk_close);
        self.close_all_action.set_enabled(allow_bulk_close);
        self.sync_tab_headers();
    }

    pub(crate) fn scroll_tab_into_view(&self, tab: &NoteTab) {
        let tab_box = tab.header_box.clone();
        let scroll = self.tabs_scroll.clone();
        glib::idle_add_local_once(move || {
            let adj = scroll.hadjustment();
            let Some(bounds) = tab_box.compute_bounds(&scroll) else {
                return;
            };
            let tab_left = adj.value() + f64::from(bounds.x());
            let tab_right = tab_left + f64::from(bounds.width());
            let view_left = adj.value();
            let view_right = view_left + adj.page_size();
            if tab_left < view_left {
                adj.set_value(tab_left.max(adj.lower()));
            } else if tab_right > view_right {
                adj.set_value((tab_right - adj.page_size()).max(adj.lower()));
            }
        });
    }

    /// Saves all dirty tabs and current session state (order, active, cursor, scroll) into SQLCipher.
    pub(crate) fn autosave_all_now(&self) {
        let borrow = self.store.borrow();
        let Some(store) = borrow.as_ref() else {
            return;
        };
        let active_id = self.active_tab().map(|t| t.id);
        let tabs = self.tabs.borrow();
        let mut session = Vec::with_capacity(tabs.len());

        for (idx, tab) in tabs.iter().enumerate() {
            let ext_meta = tab.external_file.borrow().as_ref().map(|info| ExternalRecordMeta {
                path: info.path.clone(),
                encoding: info.encoding,
                line_ending: tab.preferred_line_ending.get(),
                hash: info.last_hash,
            });
            let custom_title = tab.custom_title.borrow().clone();
            let tags = tab.tags.borrow().clone();

            let note_id = match tab.note_id.get() {
                Some(id) => {
                    if tab.needs_db_save.get() {
                        let content = tab.full_text();
                        if store
                            .update_note(
                                id,
                                &content,
                                custom_title.as_deref(),
                                &tags,
                                ext_meta.as_ref(),
                            )
                            .is_ok()
                        {
                            tab.needs_db_save.set(false);
                        }
                    }
                    id
                }
                None => {
                    let content = tab.full_text();
                    let Ok(id) = store.create_note(
                        &content,
                        custom_title.as_deref(),
                        &tags,
                        ext_meta.as_ref(),
                    ) else {
                        continue;
                    };
                    tab.note_id.set(Some(id));
                    tab.needs_db_save.set(false);
                    id
                }
            };

            session.push(SessionTabSnapshot {
                note_id,
                tab_order: idx as i32,
                cursor_offset: tab.cursor_offset(),
                scroll_y: tab.scroll_y(),
                is_active: Some(tab.id) == active_id,
                is_pinned: tab.is_pinned.get(),
                is_readonly: tab.is_readonly.get(),
            });
        }
        let _ = store.save_session(&session);
        self.autosave_first_dirty_at.set(None);
    }

    /// Schedules autosave 500 ms after typing stops, forced at least every 2 s during continuous typing.
    pub(crate) fn schedule_autosave(self: &Rc<Self>) {
        if !self.is_unlocked() {
            return;
        }
        let now = Instant::now();
        let first_dirty = self.autosave_first_dirty_at.get().unwrap_or_else(|| {
            self.autosave_first_dirty_at.set(Some(now));
            now
        });

        // If continuous typing has exceeded 2 s since last save, flush immediately!
        if now.duration_since(first_dirty) >= Duration::from_millis(AUTOSAVE_MAX_DELAY_MS) {
            if let Some(src) = self.autosave_debounce_source.borrow_mut().take() {
                src.remove();
            }
            self.autosave_all_now();
            return;
        }

        if let Some(src) = self.autosave_debounce_source.borrow_mut().take() {
            src.remove();
        }
        let s_weak = Rc::downgrade(self);
        let src = glib::timeout_add_local_once(Duration::from_millis(AUTOSAVE_IDLE_MS), move || {
            if let Some(state) = s_weak.upgrade() {
                state.autosave_debounce_source.borrow_mut().take();
                state.autosave_all_now();
            }
        });
        *self.autosave_debounce_source.borrow_mut() = Some(src);
    }

    pub(crate) fn move_note_to_trash(&self, note_id: i64) {
        self.autosave_all_now();
        let tab_page = self
            .tabs
            .borrow()
            .iter()
            .find(|t| t.note_id.get() == Some(note_id))
            .map(|t| t.page.clone());
        if let Some(page) = tab_page {
            self.suppress_tab_close_db.set(true);
            self.tab_view.close_page(&page);
            self.suppress_tab_close_db.set(false);
        }
        if let Some(store) = self.store.borrow().as_ref() {
            let _ = store.move_to_trash(note_id);
        }
        self.show_toast("Note moved to Trash.");
    }

    /// Saves everything, checkpoints & closes SQLCipher, zeroizes DB key, clears editor text & undo history.
    pub(crate) fn lock_vault(self: &Rc<Self>) {
        self.lock_vault_internal(true);
    }

    /// Background auto-lock (idle / screen lock / suspend): silently skips if no password is set.
    pub(crate) fn try_auto_lock(self: &Rc<Self>) {
        self.lock_vault_internal(false);
    }

    fn lock_vault_internal(self: &Rc<Self>, user_initiated: bool) {
        if !self.is_unlocked() {
            return;
        }
        // In skip-password (auto-unlock) mode, never spam background toasts.
        // If the user explicitly clicked Lock / pressed Ctrl+L, show a clear dialog
        // with a direct button to open Settings → Security.
        if self.vault_header.borrow().is_none() {
            if user_initiated {
                let dialog = adw::AlertDialog::builder()
                    .heading("No Password Set")
                    .body("Lx Notepad is currently set to open without a password (Auto-Unlock).\n\nSet a password first so you can lock your notes whenever you step away.")
                    .build();
                dialog.add_response("later", "Not Now");
                dialog.add_response("setup", "Set Password…");
                dialog.set_response_appearance("setup", adw::ResponseAppearance::Suggested);
                dialog.set_default_response(Some("setup"));
                dialog.set_close_response("later");

                let s = Rc::downgrade(self);
                dialog.connect_response(None, move |_, resp| {
                    if resp == "setup" {
                        let s_idle = s.clone();
                        glib::idle_add_local_once(move || {
                            if let Some(state) = s_idle.upgrade() {
                                crate::settings_dialog::show_settings_dialog_on_page(
                                    &state,
                                    "security",
                                );
                            }
                        });
                    }
                });
                dialog.present(Some(&self.window));
            }
            return;
        }
        self.find_bar.hide();
        if let Some(src) = self.autosave_debounce_source.borrow_mut().take() {
            src.remove();
        }
        if let Some(src) = self.pending_stats_source.borrow_mut().take() {
            src.remove();
        }
        if let Some(src) = self.pending_spell_source.borrow_mut().take() {
            src.remove();
        }
        self.autosave_all_now();

        // Close & checkpoint encrypted database, clear session keyring, drop key (zeroized!).
        keyring::clear_session_key();
        if let Some(store) = self.store.borrow_mut().take() {
            store.checkpoint_and_close();
        }
        self.db_key.borrow_mut().take();
        self.vault_header.borrow_mut().take();

        // Wipe all editor buffers & undo stacks and remove tabs.
        self.suppress_tab_close_db.set(true);
        let all_tabs: Vec<Rc<NoteTab>> = self.tabs.borrow().clone();
        for tab in &all_tabs {
            tab.clear_for_lock();
        }
        self.tabs.borrow_mut().clear();
        for tab in all_tabs {
            self.tab_view.close_page(&tab.page);
        }
        self.suppress_tab_close_db.set(false);
        self.rebuild_tabs_box();
        self.sync_undo_redo_actions();

        self.root_stack.set_visible_child_name("vault");
        vault_ui::present_vault_screen(self);
    }

    fn cancel_timers(&self) {
        for cell in [
            &self.pending_stats_source,
            &self.pending_spell_source,
            &self.autosave_debounce_source,
            &self.periodic_source,
            &self.sigterm_source,
            &self.clipboard_clear_source,
        ] {
            if let Some(src) = cell.borrow_mut().take() {
                src.remove();
            }
        }
        self.dbus_subs.borrow_mut().clear();
    }
}

pub fn build_main_window(
    app: &adw::Application,
    hardening: HardeningStatus,
    initial_paths: Vec<PathBuf>,
) -> adw::ApplicationWindow {
    let data_dir = app_data_dir().unwrap_or_else(|_| PathBuf::from("/tmp/lx-notepad"));
    let _ = ensure_secure_dir(&data_dir);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Lx Notepad")
        .default_width(1060)
        .default_height(690)
        .width_request(520)
        .height_request(340)
        .build();

    let editor_css = gtk4::CssProvider::new();
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &editor_css,
            gtk4::STYLE_PROVIDER_PRIORITY_USER,
        );
    }

    // --- Editor workspace layout ---
    let (title_handle, tabs_box, tabs_scroll) = build_title_bar(&window);
    let (menu_row, fmt_heading_btn, fmt_bold_btn, fmt_italic_btn) = build_menu_bar_row();
    let find_bar = FindBar::new();

    let tab_view = adw::TabView::new();
    tab_view.set_vexpand(true);
    tab_view.set_hexpand(true);

    // Floating unobtrusive exit button visible only during Focus / Zen mode.
    let exit_focus_btn = gtk4::Button::builder()
        .label("Exit Focus  ·  Esc")
        .tooltip_text("Exit Focus mode (Esc or Ctrl+Shift+J)")
        .action_name("win.focus-mode")
        .halign(gtk4::Align::End)
        .valign(gtk4::Align::End)
        .margin_end(18)
        .margin_bottom(18)
        .visible(false)
        .focus_on_click(false)
        .build();
    exit_focus_btn.add_css_class("progopad-exit-focus-btn");

    let editor_overlay = gtk4::Overlay::new();
    editor_overlay.set_child(Some(&tab_view));
    editor_overlay.add_overlay(&exit_focus_btn);
    editor_overlay.set_vexpand(true);
    editor_overlay.set_hexpand(true);

    let (
        status_bar,
        pos_label,
        counts_btn,
        sel_sep,
        sel_label,
        kind_label,
        zoom_btn,
        line_ending_btn,
        encoding_label,
    ) = build_status_bar();

    let editor_root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    editor_root.append(&title_handle);
    editor_root.append(&menu_row);
    editor_root.append(&find_bar.container);
    editor_root.append(&editor_overlay);
    editor_root.append(&status_bar);

    // --- Vault gate + Stack + Toast overlay ---
    let vault_container = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    vault_container.add_css_class("progopad-vault-bg");
    vault_container.set_hexpand(true);
    vault_container.set_vexpand(true);

    let root_stack = gtk4::Stack::new();
    root_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    root_stack.set_transition_duration(120);
    root_stack.add_named(&vault_container, Some("vault"));
    root_stack.add_named(&editor_root, Some("editor"));
    root_stack.set_visible_child_name("vault");

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&root_stack));
    window.set_content(Some(&toast_overlay));

    // --- Stateful / dynamic actions ---
    let wrap_action = gio::SimpleAction::new_stateful("word-wrap", None, &true.to_variant());
    let line_numbers_action =
        gio::SimpleAction::new_stateful("line-numbers", None, &false.to_variant());
    let theme_action = gio::SimpleAction::new_stateful(
        "theme",
        Some(glib::VariantTy::STRING),
        &"system".to_variant(),
    );
    let close_other_action = gio::SimpleAction::new("close-other-tabs", None);
    let close_all_action = gio::SimpleAction::new("close-all-tabs", None);
    let undo_action = gio::SimpleAction::new("undo", None);
    let redo_action = gio::SimpleAction::new("redo", None);
    close_other_action.set_enabled(false);
    close_all_action.set_enabled(false);
    undo_action.set_enabled(false);
    redo_action.set_enabled(false);

    let state = Rc::new(WindowState {
        window: window.clone(),
        toast_overlay,
        root_stack,
        vault_container,
        title_handle,
        menu_row,
        status_bar,
        exit_focus_btn,
        tab_view,
        tabs_box,
        tabs_scroll,
        tabs: RefCell::new(Vec::new()),
        next_tab_id: Cell::new(1),
        find_bar,
        data_dir,
        hardening,
        vault_header: RefCell::new(None),
        db_key: RefCell::new(None),
        store: RefCell::new(None),
        pending_open_paths: RefCell::new(initial_paths),
        last_activity: Cell::new(Instant::now()),
        idle_lock_secs: Cell::new(DEFAULT_IDLE_LOCK_SECS),
        clipboard_clear_secs: Cell::new(0),
        clipboard_clear_source: RefCell::new(None),
        zoom_percent: Cell::new(100),
        font_family: RefCell::new("monospace".to_string()),
        word_wrap: Cell::new(true),
        line_numbers: Cell::new(false),
        tab_width: Cell::new(4),
        insert_spaces: Cell::new(true),
        show_whitespace: Cell::new(false),
        auto_pair: Rc::new(Cell::new(false)),
        focus_mode: Cell::new(false),
        spell_check_enabled: Cell::new(false),
        theme_choice: Cell::new(ThemeChoice::System),
        editor_css,
        editor_extra_menu: build_editor_extra_menu(),
        pending_stats_source: RefCell::new(None),
        pending_spell_source: RefCell::new(None),
        autosave_debounce_source: RefCell::new(None),
        autosave_first_dirty_at: Cell::new(None),
        periodic_source: RefCell::new(None),
        sigterm_source: RefCell::new(None),
        dbus_subs: RefCell::new(Vec::new()),
        suppress_tab_close_db: Cell::new(false),
        pos_label,
        counts_btn,
        sel_sep,
        sel_label,
        kind_label,
        zoom_btn,
        line_ending_btn,
        encoding_label,
        wrap_action,
        line_numbers_action,
        theme_action,
        close_other_action,
        close_all_action,
        undo_action,
        redo_action,
        fmt_heading_btn,
        fmt_bold_btn,
        fmt_italic_btn,
    });

    ACTIVE_WINDOW_STATE.with(|slot| *slot.borrow_mut() = Some(Rc::downgrade(&state)));

    state.apply_editor_css();
    state.sync_theme_appearance();

    register_actions(&state, app);
    connect_tab_view_signals(&state);
    connect_theme_observer(&state);
    connect_file_drop(&state, &editor_root);
    find_bar::wire_find_bar(&state);
    attach_activity_tracker(&state);

    // Subscribe to screen lock & suspend signals (auto-lock).
    let s_lock = Rc::downgrade(&state);
    let subs = autolock::subscribe_system_lock_signals(move || {
        if let Some(state) = s_lock.upgrade() {
            state.try_auto_lock();
        }
    });
    *state.dbus_subs.borrow_mut() = subs;

    // Periodic idle-lock check (every 5 seconds).
    let s_idle = Rc::downgrade(&state);
    let idle_src = glib::timeout_add_local(Duration::from_secs(5), move || {
        let Some(state) = s_idle.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let timeout = state.idle_lock_secs.get();
        if timeout > 0
            && state.is_unlocked()
            && state.last_activity.get().elapsed() >= Duration::from_secs(timeout)
        {
            state.try_auto_lock();
        }
        glib::ControlFlow::Continue
    });
    *state.periodic_source.borrow_mut() = Some(idle_src);

    // SIGTERM handler: autosave, checkpoint, close DB cleanly before quitting.
    let s_term = Rc::downgrade(&state);
    let app_for_term = app.clone();
    let term_src = autolock::start_sigterm_watcher(move || {
        if let Some(state) = s_term.upgrade() {
            state.autosave_all_now();
            if let Some(store) = state.store.borrow_mut().take() {
                store.checkpoint_and_close();
            }
        }
        app_for_term.quit();
    });
    *state.sigterm_source.borrow_mut() = Some(term_src);

    // Save session & close SQLCipher cleanly on window close (never show a save prompt!).
    let s_close = Rc::downgrade(&state);
    window.connect_close_request(move |_| {
        if let Some(state) = s_close.upgrade() {
            state.autosave_all_now();
            if let Some(store) = state.store.borrow_mut().take() {
                store.checkpoint_and_close();
            }
            state.db_key.borrow_mut().take();
        }
        glib::Propagation::Proceed
    });

    // Keep WindowState alive for the full lifetime of the window, breaking cycles on destroy.
    let state_holder = Rc::new(RefCell::new(Some(state.clone())));
    let holder_for_destroy = state_holder.clone();
    window.connect_destroy(move |_| {
        if let Some(st) = holder_for_destroy.borrow_mut().take() {
            st.cancel_timers();
        }
        ACTIVE_WINDOW_STATE.with(|slot| *slot.borrow_mut() = None);
    });

    // Startup unlock strategy:
    // 1. Fresh install (neither vault.bin nor auto_key.bin) -> show clear Password vs Skip choice screen.
    // 2. Auto-Unlock mode (auto_key.bin exists, no vault.bin) -> open directly with zero prompt!
    // 3. Password mode (vault.bin exists) -> try Secret Service session keyring first, else show Unlock.
    if !state.vault_path().exists() {
        let auto_path = state.auto_key_path();
        if auto_path.exists()
            && let Ok(auto_key) = DbKey::load_auto_key(&auto_path)
        {
            on_vault_unlocked(&state, None, auto_key);
            return window;
        }
    } else if let Some(session_key) = keyring::load_session_key()
        && let Ok(header) = VaultHeader::load_from_file(&state.vault_path())
    {
        on_vault_unlocked(&state, Some(header), session_key);
        return window;
    }
    vault_ui::present_vault_screen(&state);

    window
}

/// Called after the user creates a vault, skips password, or successfully unlocks it.
pub(crate) fn on_vault_unlocked(
    state: &Rc<WindowState>,
    header: Option<VaultHeader>,
    db_key: DbKey,
) {
    let store = match EncryptedStore::open(&state.db_path(), &db_key) {
        Ok(s) => s,
        Err(msg) => {
            state.show_toast(&msg);
            return;
        }
    };

    // Load saved settings from the encrypted DB.
    if let Ok(Some(theme)) = store.get_setting("theme") {
        let choice = ThemeChoice::from_str(&theme);
        state.theme_choice.set(choice);
        state.theme_action.set_state(&choice.as_str().to_variant());
        adw::StyleManager::default().set_color_scheme(choice.to_color_scheme());
    }
    if let Ok(Some(font)) = store.get_setting("font_family") {
        *state.font_family.borrow_mut() = font;
    }
    if let Ok(Some(wrap)) = store.get_setting("word_wrap") {
        let enabled = wrap == "1";
        state.word_wrap.set(enabled);
        state.wrap_action.set_state(&enabled.to_variant());
    }
    if let Ok(Some(ln)) = store.get_setting("line_numbers") {
        let enabled = ln == "1";
        state.line_numbers.set(enabled);
        state.line_numbers_action.set_state(&enabled.to_variant());
    }
    if let Ok(Some(sc)) = store.get_setting("spell_check") {
        state.spell_check_enabled.set(sc == "1" && spellcheck::detect_backend().is_some());
    }
    if let Ok(Some(tw)) = store.get_setting("tab_width")
        && let Ok(v) = tw.parse::<u32>()
    {
        state.tab_width.set(v);
    }
    if let Ok(Some(sp)) = store.get_setting("insert_spaces") {
        state.insert_spaces.set(sp == "1");
    }
    if let Ok(Some(ws)) = store.get_setting("show_whitespace") {
        state.show_whitespace.set(ws == "1");
    }
    if let Ok(Some(ap)) = store.get_setting("auto_pair") {
        state.auto_pair.set(ap == "1");
    }
    if let Ok(Some(idle)) = store.get_setting("idle_lock_secs")
        && let Ok(v) = idle.parse::<u64>()
    {
        state.idle_lock_secs.set(v);
    }
    if let Ok(Some(clip)) = store.get_setting("clipboard_clear_secs")
        && let Ok(v) = clip.parse::<u64>()
    {
        state.clipboard_clear_secs.set(v);
    }

    // One-time automatic default-app setup for everyday notepad, subtitle, doc, diff,
    // and unassigned formats (runs off-thread; never overwrites assigned code editors,
    // and never re-applies once the user customizes defaults).
    let needs_auto_defaults = !crate::mime_defaults::is_sandboxed()
        && crate::mime_defaults::is_desktop_file_installed()
        && store
            .get_setting("auto_defaults_applied")
            .ok()
            .flatten()
            .as_deref()
            != Some("1");
    if needs_auto_defaults {
        let _ = store.set_setting("auto_defaults_applied", "1");
        let _ = gio::spawn_blocking(|| {
            crate::mime_defaults::apply_recommended_defaults_once();
        });
    }

    // Remember unlocked key in the RAM-backed Secret Service session keyring (best effort).
    if header.is_some() {
        let key_copy = db_key.clone();
        let _ = gio::spawn_blocking(move || {
            keyring::store_session_key(&key_copy);
        });
    }

    *state.vault_header.borrow_mut() = header;
    *state.db_key.borrow_mut() = Some(db_key);
    let open_notes = store.list_open_notes().unwrap_or_default();
    *state.store.borrow_mut() = Some(store);

    state.apply_editor_css();
    state.sync_theme_appearance();
    state.note_user_activity();

    // Restore previous session tabs, cursor offsets, and scroll positions.
    let mut active_tab_to_select: Option<Rc<NoteTab>> = None;
    for note in open_notes {
        let tab = restore_tab_from_record(state, note);
        if active_tab_to_select.is_none() {
            active_tab_to_select = Some(tab);
        }
    }
    // Check specifically which note had is_active.
    if let Some(store) = state.store.borrow().as_ref()
        && let Ok(open) = store.list_open_notes()
        && let Some(active_note) = open.iter().find(|n| n.is_active)
        && let Some(tab) = state
            .tabs
            .borrow()
            .iter()
            .find(|t| t.note_id.get() == Some(active_note.id))
            .cloned()
    {
        active_tab_to_select = Some(tab);
    }

    if state.tabs.borrow().is_empty() {
        let tab = create_tab(state);
        active_tab_to_select = Some(tab);
    }

    state.root_stack.set_visible_child_name("editor");

    if let Some(tab) = active_tab_to_select {
        state.tab_view.set_selected_page(&tab.page);
        state.update_status_cursor(&tab);
        state.update_status_stats(tab.stats.get());
        state.update_status_file_info(&tab);
        state.update_selection_display(&tab);
        tab.view.grab_focus();
    }

    // Open any files passed via command line / file manager while locked.
    let pending: Vec<PathBuf> = state.pending_open_paths.borrow_mut().drain(..).collect();
    for path in pending {
        open_external_path(state, path);
    }
}

fn restore_tab_from_record(state: &Rc<WindowState>, note: crate::storage::StoredNote) -> Rc<NoteTab> {
    let tab = create_tab(state);
    tab.note_id.set(Some(note.id));
    *tab.tags.borrow_mut() = note.tags;
    tab.preferred_line_ending.set(note.external_eol);
    tab.load_text_clean(&note.content);
    if let Some(path) = note.external_path {
        let info = ExternalFileInfo {
            path,
            encoding: note.external_encoding,
            last_hash: note.external_hash.unwrap_or(0),
        };
        tab.set_external_file(Some(info));
        if let Some(ref ext) = *tab.external_file.borrow()
            && crate::file_formats::file_changed_on_disk(ext)
        {
            tab.set_dirty(true);
        }
    }
    if let Some(custom) = note.custom_title {
        tab.set_custom_title(Some(custom));
    }
    tab.set_pinned(note.is_pinned);
    tab.set_readonly(note.is_readonly);
    tab.needs_db_save.set(false);
    let stats = compute_stats(&note.content);
    tab.stats.set(stats);
    tab.set_cursor_offset(note.cursor_offset);
    tab.set_scroll_y_deferred(note.scroll_y);
    tab.refresh_title();
    tab
}

/// Opens a note by ID from Search All Notes, Notes List, or `Ctrl+Shift+T`.
pub(crate) fn open_note_by_id(state: &Rc<WindowState>, note_id: i64, jump_char_offset: Option<i32>) {
    if let Some(existing) = state
        .tabs
        .borrow()
        .iter()
        .find(|t| t.note_id.get() == Some(note_id))
        .cloned()
    {
        state.tab_view.set_selected_page(&existing.page);
        if let Some(off) = jump_char_offset {
            existing.set_cursor_offset(off);
        }
        state.scroll_tab_into_view(&existing);
        existing.view.grab_focus();
        return;
    }

    let note_opt = state
        .store
        .borrow()
        .as_ref()
        .and_then(|s| s.get_note(note_id).ok().flatten());
    let Some(note) = note_opt else {
        return;
    };
    if let Some(s) = state.store.borrow().as_ref() {
        let _ = s.mark_tab_open(note_id);
    }
    let tab = restore_tab_from_record(state, note);
    if let Some(off) = jump_char_offset {
        tab.set_cursor_offset(off);
    }
    state.tab_view.set_selected_page(&tab.page);
    state.update_status_cursor(&tab);
    state.update_status_stats(tab.stats.get());
    state.update_status_file_info(&tab);
    state.scroll_tab_into_view(&tab);
    tab.view.grab_focus();
}

fn attach_activity_tracker(state: &Rc<WindowState>) {
    let key = gtk4::EventControllerKey::new();
    key.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let s = Rc::downgrade(state);
    key.connect_key_pressed(move |_, keyval, _, _| {
        if let Some(state) = s.upgrade() {
            state.note_user_activity();
            if keyval == gdk::Key::Escape
                && state.focus_mode.get()
                && !state.find_bar.visible_flag.get()
            {
                state.toggle_focus_mode();
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });
    state.window.add_controller(key);

    let click = gtk4::GestureClick::new();
    click.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let s = Rc::downgrade(state);
    click.connect_pressed(move |_, _, _, _| {
        if let Some(state) = s.upgrade() {
            state.note_user_activity();
        }
    });
    state.window.add_controller(click);
}

fn attach_window_move_drag(widget: &impl IsA<gtk4::Widget>, window: &adw::ApplicationWindow) {
    let drag = gtk4::GestureDrag::new();
    drag.set_button(gdk::BUTTON_PRIMARY);
    let win_weak = window.downgrade();
    drag.connect_drag_update(move |gesture, offset_x, offset_y| {
        if offset_x.abs() + offset_y.abs() < 6.0 {
            return;
        }
        let Some(win) = win_weak.upgrade() else {
            return;
        };
        let Some(surface) = win.surface() else {
            return;
        };
        let Ok(toplevel) = surface.downcast::<gdk::Toplevel>() else {
            return;
        };
        let Some(device) = gesture.device() else {
            return;
        };
        let (sx, sy) = gesture.start_point().unwrap_or((0.0, 0.0));
        let ts = gesture.current_event_time();
        gesture.reset();
        toplevel.begin_move(&device, gdk::BUTTON_PRIMARY as i32, sx, sy, ts);
    });
    widget.add_controller(drag);
}

fn build_title_bar(
    window: &adw::ApplicationWindow,
) -> (gtk4::WindowHandle, gtk4::Box, gtk4::ScrolledWindow) {
    let title_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    title_row.add_css_class("progopad-titlebar");

    let app_icon = load_app_icon_widget(20);
    app_icon.add_css_class("progopad-app-icon");
    app_icon.set_valign(gtk4::Align::Center);
    app_icon.set_tooltip_text(Some("Lx Notepad by Progomon"));
    attach_window_move_drag(&app_icon, window);
    title_row.append(&app_icon);

    let tabs_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    tabs_box.add_css_class("progopad-tabs-box");
    tabs_box.set_valign(gtk4::Align::End);

    let tabs_scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::External)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .propagate_natural_width(true)
        .min_content_width(162)
        .hexpand(false)
        .valign(gtk4::Align::Fill)
        .child(&tabs_box)
        .build();
    tabs_scroll.add_css_class("progopad-tabs-scroll");

    let wheel_controller =
        gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let scroll_for_wheel = tabs_scroll.clone();
    wheel_controller.connect_scroll(move |_, _dx, dy| {
        let adj = scroll_for_wheel.hadjustment();
        if adj.upper() > adj.page_size() {
            let next = (adj.value() + dy * 48.0).clamp(adj.lower(), adj.upper() - adj.page_size());
            adj.set_value(next);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    tabs_scroll.add_controller(wheel_controller);
    title_row.append(&tabs_scroll);

    let new_tab_btn = gtk4::Button::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text("New tab (Ctrl+N)")
        .action_name("win.new-tab")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    new_tab_btn.add_css_class("flat");
    new_tab_btn.add_css_class("progopad-new-tab-btn");
    title_row.append(&new_tab_btn);

    let title_spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    title_spacer.set_hexpand(true);
    attach_window_move_drag(&title_spacer, window);
    title_row.append(&title_spacer);

    let window_controls = gtk4::WindowControls::new(gtk4::PackType::End);
    window_controls.set_decoration_layout(Some(":minimize,maximize,close"));
    window_controls.set_valign(gtk4::Align::Center);
    window_controls.add_css_class("progopad-window-controls");
    title_row.append(&window_controls);

    let title_handle = gtk4::WindowHandle::new();
    title_handle.set_child(Some(&title_row));
    (title_handle, tabs_box, tabs_scroll)
}

fn build_formatting_toolbar() -> (gtk4::Box, gtk4::MenuButton, gtk4::Button, gtk4::Button) {
    let bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    bar.add_css_class("progopad-fmt-bar");
    bar.set_valign(gtk4::Align::Center);

    // Heading dropdown (H1 / H2 / H3 / Normal)
    let h_menu = gio::Menu::new();
    h_menu.append(Some("Heading 1"), Some("win.fmt-h1"));
    h_menu.append(Some("Heading 2"), Some("win.fmt-h2"));
    h_menu.append(Some("Heading 3"), Some("win.fmt-h3"));
    h_menu.append(Some("Normal text"), Some("win.fmt-normal"));
    let h_btn = gtk4::MenuButton::builder()
        .label("NT")
        .menu_model(&h_menu)
        .tooltip_text("Heading style: NT (Normal text), H1, H2, H3 (Ctrl+Alt+0/1/2/3)")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    h_btn.add_css_class("flat");
    h_btn.add_css_class("progopad-fmt-btn");
    h_btn.add_css_class("progopad-fmt-heading");

    // Lists dropdown (Bullet / Numbered / Checklist / Toggle Done)
    let l_menu = gio::Menu::new();
    l_menu.append(Some("Bullet List"), Some("win.list-bullet"));
    l_menu.append(Some("Numbered List"), Some("win.list-numbered"));
    l_menu.append(Some("Checklist"), Some("win.list-checklist"));
    l_menu.append(Some("Toggle Done"), Some("win.list-toggle-done"));
    let l_btn = gtk4::MenuButton::builder()
        .icon_name("view-list-bullet-symbolic")
        .menu_model(&l_menu)
        .tooltip_text("List formatting")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    l_btn.add_css_class("flat");
    l_btn.add_css_class("progopad-fmt-btn");

    // Bold
    let bold_btn = gtk4::Button::builder()
        .label("B")
        .tooltip_text("Bold (Ctrl+B)")
        .action_name("win.fmt-bold")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    bold_btn.add_css_class("flat");
    bold_btn.add_css_class("progopad-fmt-btn");
    bold_btn.add_css_class("progopad-fmt-bold");

    // Italic
    let italic_btn = gtk4::Button::builder()
        .label("I")
        .tooltip_text("Italic (Ctrl+I)")
        .action_name("win.fmt-italic")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    italic_btn.add_css_class("flat");
    italic_btn.add_css_class("progopad-fmt-btn");
    italic_btn.add_css_class("progopad-fmt-italic");

    // Crisp vector chain-link icon (works identically on every Linux icon theme)
    let link_icon = gtk4::DrawingArea::builder()
        .content_width(18)
        .content_height(18)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .build();
    link_icon.set_draw_func(|area, cr, w, h| {
        let fg = area.color();
        cr.set_source_rgba(
            f64::from(fg.red()),
            f64::from(fg.green()),
            f64::from(fg.blue()),
            f64::from(fg.alpha()),
        );
        cr.set_line_width(1.55);
        cr.set_line_cap(gtk4::cairo::LineCap::Round);
        cr.translate(f64::from(w) / 2.0, f64::from(h) / 2.0);
        cr.rotate(-std::f64::consts::FRAC_PI_4);
        // Left pill arc (open toward center)
        cr.new_sub_path();
        cr.arc(-3.6, 0.0, 2.7, std::f64::consts::FRAC_PI_2, 3.0 * std::f64::consts::FRAC_PI_2);
        cr.line_to(-1.2, -2.7);
        cr.move_to(-3.6, 2.7);
        cr.line_to(-1.2, 2.7);
        let _ = cr.stroke();
        // Right pill arc (open toward center)
        cr.new_sub_path();
        cr.arc(3.6, 0.0, 2.7, -std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
        cr.line_to(1.2, 2.7);
        cr.move_to(3.6, -2.7);
        cr.line_to(1.2, -2.7);
        let _ = cr.stroke();
        // Center bridge bar
        cr.move_to(-2.1, 0.0);
        cr.line_to(2.1, 0.0);
        let _ = cr.stroke();
    });

    // Insert Markdown link
    let link_btn = gtk4::Button::builder()
        .child(&link_icon)
        .tooltip_text("Insert link (Ctrl+Shift+L)")
        .action_name("win.fmt-link")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    link_btn.add_css_class("flat");
    link_btn.add_css_class("progopad-fmt-btn");

    // Clear Markdown formatting
    let clear_btn = gtk4::Button::builder()
        .icon_name("edit-clear-symbolic")
        .tooltip_text("Clear formatting (Ctrl+Shift+\\)")
        .action_name("win.fmt-clear")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    clear_btn.add_css_class("flat");
    clear_btn.add_css_class("progopad-fmt-btn");

    bar.append(&h_btn);
    bar.append(&l_btn);
    bar.append(&bold_btn);
    bar.append(&italic_btn);
    bar.append(&link_btn);
    bar.append(&clear_btn);
    (bar, h_btn, bold_btn, italic_btn)
}

fn build_menu_bar_row() -> (gtk4::Box, gtk4::MenuButton, gtk4::Button, gtk4::Button) {
    let menu_bar = gtk4::PopoverMenuBar::from_model(Some(&build_menu_bar_model()));
    menu_bar.add_css_class("progopad-menubar");
    menu_bar.set_valign(gtk4::Align::Center);

    let left_spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    left_spacer.set_hexpand(true);

    let (fmt_toolbar, h_btn, bold_btn, italic_btn) = build_formatting_toolbar();

    let right_spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    right_spacer.set_hexpand(true);

    let lock_btn = gtk4::Button::builder()
        .icon_name("changes-prevent-symbolic")
        .tooltip_text("Lock Vault (Ctrl+L)")
        .action_name("win.lock-vault")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    lock_btn.add_css_class("flat");
    lock_btn.add_css_class("progopad-settings-btn");

    let settings_btn = gtk4::Button::builder()
        .icon_name("emblem-system-symbolic")
        .tooltip_text("Settings (Ctrl+,)")
        .action_name("win.open-settings")
        .valign(gtk4::Align::Center)
        .focus_on_click(false)
        .build();
    settings_btn.add_css_class("flat");
    settings_btn.add_css_class("progopad-settings-btn");

    let menu_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 2);
    menu_row.add_css_class("progopad-menubar-row");
    menu_row.append(&menu_bar);
    menu_row.append(&left_spacer);
    menu_row.append(&fmt_toolbar);
    menu_row.append(&right_spacer);
    menu_row.append(&lock_btn);
    menu_row.append(&settings_btn);
    (menu_row, h_btn, bold_btn, italic_btn)
}

fn build_status_bar() -> (
    gtk4::Box,
    gtk4::Label,
    gtk4::Button,
    gtk4::Separator,
    gtk4::Label,
    gtk4::Label,
    gtk4::Button,
    gtk4::Button,
    gtk4::Label,
) {
    let pos_label = gtk4::Label::new(Some("Ln 1, Col 1"));
    let counts_btn = gtk4::Button::builder()
        .label("0 words  ·  0 chars")
        .tooltip_text("Click for detailed text statistics")
        .action_name("win.show-stats")
        .focus_on_click(false)
        .build();
    counts_btn.add_css_class("flat");
    counts_btn.add_css_class("progopad-status-btn");
    let sel_sep = status_separator();
    let sel_label = gtk4::Label::new(Some(""));
    sel_sep.set_visible(false);
    sel_label.set_visible(false);

    let kind_label = gtk4::Label::new(Some("Plain text"));

    let status_spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    status_spacer.set_hexpand(true);

    let zoom_btn = gtk4::Button::builder()
        .label("100%")
        .tooltip_text("Reset zoom (Ctrl+0)")
        .action_name("win.zoom-reset")
        .focus_on_click(false)
        .build();
    zoom_btn.add_css_class("flat");
    zoom_btn.add_css_class("progopad-status-btn");

    let line_ending_btn = gtk4::Button::builder()
        .label("LF")
        .tooltip_text("Toggle line ending (LF / CRLF)")
        .action_name("win.toggle-line-ending")
        .focus_on_click(false)
        .build();
    line_ending_btn.add_css_class("flat");
    line_ending_btn.add_css_class("progopad-status-btn");

    let encoding_label = gtk4::Label::new(Some("UTF-8"));

    let status_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    status_bar.add_css_class("progopad-statusbar");
    status_bar.append(&pos_label);
    status_bar.append(&status_separator());
    status_bar.append(&counts_btn);
    status_bar.append(&sel_sep);
    status_bar.append(&sel_label);
    status_bar.append(&status_separator());
    status_bar.append(&kind_label);
    status_bar.append(&status_spacer);
    status_bar.append(&zoom_btn);
    status_bar.append(&status_separator());
    status_bar.append(&line_ending_btn);
    status_bar.append(&status_separator());
    status_bar.append(&encoding_label);

    (
        status_bar,
        pos_label,
        counts_btn,
        sel_sep,
        sel_label,
        kind_label,
        zoom_btn,
        line_ending_btn,
        encoding_label,
    )
}

fn status_separator() -> gtk4::Separator {
    let sep = gtk4::Separator::new(gtk4::Orientation::Vertical);
    sep.add_css_class("progopad-status-sep");
    sep
}

pub(crate) fn load_app_icon_widget(size_px: i32) -> gtk4::Image {
    let bytes = glib::Bytes::from_static(APP_ICON_PNG);
    let stream = gio::MemoryInputStream::from_bytes(&bytes);
    match gdk::gdk_pixbuf::Pixbuf::from_stream_at_scale(
        &stream,
        size_px * 2,
        size_px * 2,
        true,
        gio::Cancellable::NONE,
    ) {
        Ok(pixbuf) => {
            let texture = gdk::Texture::for_pixbuf(&pixbuf);
            let image = gtk4::Image::from_paintable(Some(&texture));
            image.set_pixel_size(size_px);
            image
        }
        Err(_) => {
            let image = gtk4::Image::from_icon_name("text-editor-symbolic");
            image.set_pixel_size(size_px);
            image
        }
    }
}

fn build_editor_extra_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let style_sec = gio::Menu::new();
    style_sec.append(Some("Bold"), Some("win.fmt-bold"));
    style_sec.append(Some("Italic"), Some("win.fmt-italic"));
    style_sec.append(Some("Strikethrough"), Some("win.fmt-strike"));
    style_sec.append(Some("Inline Code"), Some("win.fmt-code"));
    style_sec.append(Some("Clear Formatting"), Some("win.fmt-clear"));
    menu.append_section(None, &style_sec);

    let lists = gio::Menu::new();
    lists.append(Some("Bullet List"), Some("win.list-bullet"));
    lists.append(Some("Numbered List"), Some("win.list-numbered"));
    lists.append(Some("Checklist"), Some("win.list-checklist"));
    lists.append(Some("Toggle Done"), Some("win.list-toggle-done"));
    menu.append_section(None, &lists);

    let insert = gio::Menu::new();
    insert.append(Some("Insert Link…"), Some("win.fmt-link"));
    insert.append(Some("Open Link in Browser"), Some("win.open-link"));
    insert.append(Some("Insert Divider"), Some("win.insert-divider"));
    insert.append(Some("Insert Date and Time"), Some("win.insert-datetime"));
    menu.append_section(None, &insert);
    menu
}

fn build_menu_bar_model() -> gio::Menu {
    let root = gio::Menu::new();

    // File
    let file_menu = gio::Menu::new();
    let file_open = gio::Menu::new();
    file_open.append(Some("New Tab"), Some("win.new-tab"));
    file_open.append(Some("Open File…"), Some("win.open-file"));
    file_open.append(Some("Quick Switch Note…"), Some("win.quick-switch"));
    file_open.append(Some("All Notes & Trash…"), Some("win.notes-list"));
    file_open.append(Some("Reopen Closed Tab"), Some("win.reopen-tab"));
    file_menu.append_section(None, &file_open);

    let file_export = gio::Menu::new();
    file_export.append(Some("Copy into Notes (Encrypted)"), Some("win.copy-to-notes"));
    file_export.append(Some("Save As…"), Some("win.save-file-as"));
    file_export.append(Some("Print…"), Some("win.print"));
    file_menu.append_section(None, &file_export);

    let file_tabs = gio::Menu::new();
    file_tabs.append(Some("Rename Tab…"), Some("win.rename-tab"));
    file_tabs.append(Some("Close Tab"), Some("win.close-tab"));
    file_menu.append_section(None, &file_tabs);

    let file_sec = gio::Menu::new();
    file_sec.append(Some("Lock Vault"), Some("win.lock-vault"));
    file_sec.append(Some("Quit"), Some("app.quit"));
    file_menu.append_section(None, &file_sec);
    root.append_submenu(Some("_File"), &file_menu);

    // Edit
    let edit_menu = gio::Menu::new();
    let edit_undo = gio::Menu::new();
    edit_undo.append(Some("Undo"), Some("win.undo"));
    edit_undo.append(Some("Redo"), Some("win.redo"));
    edit_menu.append_section(None, &edit_undo);

    let edit_clip = gio::Menu::new();
    edit_clip.append(Some("Cut"), Some("win.cut"));
    edit_clip.append(Some("Copy"), Some("win.copy"));
    edit_clip.append(Some("Paste"), Some("win.paste"));
    edit_clip.append(Some("Select All"), Some("win.select-all"));
    edit_menu.append_section(None, &edit_clip);

    let edit_find = gio::Menu::new();
    edit_find.append(Some("Find…"), Some("win.find"));
    edit_find.append(Some("Replace…"), Some("win.replace"));
    edit_find.append(Some("Find Next"), Some("win.find-next"));
    edit_find.append(Some("Search All Notes…"), Some("win.search-all"));
    edit_find.append(Some("Go to Line…"), Some("win.goto-line"));
    edit_menu.append_section(None, &edit_find);

    let lists_menu = gio::Menu::new();
    let list_types = gio::Menu::new();
    list_types.append(Some("Bullet List (•)"), Some("win.list-bullet"));
    list_types.append(Some("Numbered List (1.)"), Some("win.list-numbered"));
    list_types.append(Some("Checklist ([ ])"), Some("win.list-checklist"));
    lists_menu.append_section(None, &list_types);

    let list_ops = gio::Menu::new();
    list_ops.append(Some("Toggle Done"), Some("win.list-toggle-done"));
    list_ops.append(Some("Renumber Lists"), Some("win.list-renumber"));
    list_ops.append(Some("Indent"), Some("win.indent-lines"));
    list_ops.append(Some("Outdent"), Some("win.outdent-lines"));
    lists_menu.append_section(None, &list_ops);
    edit_menu.append_submenu(Some("Lists"), &lists_menu);

    let fmt_menu = gio::Menu::new();
    let text_styles = gio::Menu::new();
    text_styles.append(Some("Heading 1"), Some("win.fmt-h1"));
    text_styles.append(Some("Heading 2"), Some("win.fmt-h2"));
    text_styles.append(Some("Heading 3"), Some("win.fmt-h3"));
    text_styles.append(Some("Normal Text"), Some("win.fmt-normal"));
    text_styles.append(Some("Bold"), Some("win.fmt-bold"));
    text_styles.append(Some("Italic"), Some("win.fmt-italic"));
    text_styles.append(Some("Strikethrough"), Some("win.fmt-strike"));
    text_styles.append(Some("Inline Code"), Some("win.fmt-code"));
    text_styles.append(Some("Insert Link…"), Some("win.fmt-link"));
    text_styles.append(Some("Clear Formatting"), Some("win.fmt-clear"));
    fmt_menu.append_section(None, &text_styles);

    let line_ops = gio::Menu::new();
    line_ops.append(Some("Duplicate Line"), Some("win.duplicate-line"));
    line_ops.append(Some("Move Line Up"), Some("win.move-line-up"));
    line_ops.append(Some("Move Line Down"), Some("win.move-line-down"));
    line_ops.append(Some("Insert Divider"), Some("win.insert-divider"));
    fmt_menu.append_section(None, &line_ops);

    let clean_ops = gio::Menu::new();
    clean_ops.append(Some("Sort Lines A–Z"), Some("win.sort-lines-asc"));
    clean_ops.append(Some("Sort Lines Z–A"), Some("win.sort-lines-desc"));
    clean_ops.append(Some("Trim Trailing Spaces"), Some("win.trim-spaces"));
    clean_ops.append(Some("Remove Blank Lines"), Some("win.remove-blank-lines"));
    fmt_menu.append_section(None, &clean_ops);

    let case_menu = gio::Menu::new();
    case_menu.append(Some("UPPERCASE"), Some("win.case-upper"));
    case_menu.append(Some("lowercase"), Some("win.case-lower"));
    case_menu.append(Some("Title Case"), Some("win.case-title"));
    fmt_menu.append_submenu(Some("Change Case"), &case_menu);
    edit_menu.append_submenu(Some("Format"), &fmt_menu);

    let edit_insert = gio::Menu::new();
    edit_insert.append(Some("Open Link in Browser"), Some("win.open-link"));
    edit_insert.append(Some("Insert Date and Time"), Some("win.insert-datetime"));
    edit_menu.append_section(None, &edit_insert);
    root.append_submenu(Some("_Edit"), &edit_menu);

    // View
    let view_menu = gio::Menu::new();
    let view_toggles = gio::Menu::new();
    view_toggles.append(Some("Word Wrap"), Some("win.word-wrap"));
    view_toggles.append(Some("Line Numbers"), Some("win.line-numbers"));
    view_menu.append_section(None, &view_toggles);

    let view_zoom = gio::Menu::new();
    view_zoom.append(Some("Zoom In"), Some("win.zoom-in"));
    view_zoom.append(Some("Zoom Out"), Some("win.zoom-out"));
    view_zoom.append(Some("Reset Zoom"), Some("win.zoom-reset"));
    view_menu.append_section(None, &view_zoom);

    let theme_menu = gio::Menu::new();
    theme_menu.append(Some("System"), Some("win.theme::system"));
    theme_menu.append(Some("Light"), Some("win.theme::light"));
    theme_menu.append(Some("Dark"), Some("win.theme::dark"));
    view_menu.append_submenu(Some("Theme"), &theme_menu);

    let view_fs = gio::Menu::new();
    view_fs.append(Some("Focus / Zen Mode"), Some("win.focus-mode"));
    view_fs.append(Some("Full Screen"), Some("win.fullscreen"));
    view_fs.append(Some("Text Statistics…"), Some("win.show-stats"));
    view_fs.append(Some("Keyboard Shortcuts…"), Some("win.show-shortcuts"));
    view_fs.append(Some("Settings…"), Some("win.open-settings"));
    view_fs.append(Some("About Lx Notepad"), Some("win.about"));
    view_menu.append_section(None, &view_fs);
    root.append_submenu(Some("_View"), &view_menu);

    root
}

pub(crate) fn create_tab(state: &Rc<WindowState>) -> Rc<NoteTab> {
    let id = state.next_tab_id.get();
    state.next_tab_id.set(id + 1);

    let tab = Rc::new(NoteTab::new(
        id,
        &state.tab_view,
        state.word_wrap.get(),
        state.line_numbers.get(),
        state.is_dark(),
        &state.editor_extra_menu,
    ));
    tab.apply_tab_and_whitespace(
        state.tab_width.get(),
        state.insert_spaces.get(),
        state.show_whitespace.get(),
    );
    editor_ops::attach_smart_keys(&tab, state.auto_pair.clone());
    tab.setup_drag_visuals();

    let s_close = Rc::downgrade(state);
    let page_for_close = tab.page.clone();
    tab.close_btn.connect_clicked(move |_| {
        if let Some(state) = s_close.upgrade() {
            state.tab_view.close_page(&page_for_close);
        }
    });

    let click_primary = gtk4::GestureClick::new();
    click_primary.set_button(gdk::BUTTON_PRIMARY);
    let s_sel = Rc::downgrade(state);
    let page_for_sel = tab.page.clone();
    click_primary.connect_pressed(move |_, n_press, _, _| {
        if let Some(state) = s_sel.upgrade() {
            state.tab_view.set_selected_page(&page_for_sel);
            if n_press == 2 {
                show_rename_dialog(&state, None);
            }
        }
    });
    tab.header_box.add_controller(click_primary);

    let click_middle = gtk4::GestureClick::new();
    click_middle.set_button(gdk::BUTTON_MIDDLE);
    let s_mid = Rc::downgrade(state);
    let page_for_mid = tab.page.clone();
    click_middle.connect_pressed(move |_, _, _, _| {
        if let Some(state) = s_mid.upgrade() {
            state.tab_view.close_page(&page_for_mid);
        }
    });
    tab.header_box.add_controller(click_middle);

    let click_secondary = gtk4::GestureClick::new();
    click_secondary.set_button(gdk::BUTTON_SECONDARY);
    let s_ctx = Rc::downgrade(state);
    let header_for_ctx = tab.header_box.clone();
    let tab_id_for_ctx = id;
    click_secondary.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk4::EventSequenceState::Claimed);
        if let Some(state) = s_ctx.upgrade() {
            show_tab_context_popover(&state, tab_id_for_ctx, &header_for_ctx, x, y);
        }
    });
    tab.header_box.add_controller(click_secondary);

    // Drag-to-move window when holding a single tab (when multiple tabs exist, DragSource reorders).
    let tab_drag = gtk4::GestureDrag::new();
    tab_drag.set_button(gdk::BUTTON_PRIMARY);
    let s_move = Rc::downgrade(state);
    tab_drag.connect_drag_update(move |gesture, dx, dy| {
        if dx.abs() + dy.abs() < 8.0 {
            return;
        }
        let Some(state) = s_move.upgrade() else {
            return;
        };
        if state.tabs.borrow().len() > 1 {
            return;
        }
        let Some(surface) = state.window.surface() else {
            return;
        };
        let Ok(toplevel) = surface.downcast::<gdk::Toplevel>() else {
            return;
        };
        let Some(device) = gesture.device() else {
            return;
        };
        let (sx, sy) = gesture.start_point().unwrap_or((0.0, 0.0));
        let ts = gesture.current_event_time();
        gesture.reset();
        toplevel.begin_move(&device, gdk::BUTTON_PRIMARY as i32, sx, sy, ts);
    });
    tab.header_box.add_controller(tab_drag);

    let drop_target = gtk4::DropTarget::new(u64::static_type(), gdk::DragAction::MOVE);
    let s_motion = Rc::downgrade(state);
    let target_id_motion = id;
    drop_target.connect_motion(move |_, x, _| {
        if let Some(state) = s_motion.upgrade() {
            for t in state.tabs.borrow().iter() {
                if t.id == target_id_motion {
                    let mid = f64::from(t.header_box.width().max(1)) / 2.0;
                    t.set_drop_indicator(Some(x < mid));
                } else {
                    t.set_drop_indicator(None);
                }
            }
        }
        gdk::DragAction::MOVE
    });

    let s_leave = Rc::downgrade(state);
    let target_id_leave = id;
    drop_target.connect_leave(move |_| {
        if let Some(state) = s_leave.upgrade()
            && let Some(t) = state.tab_by_id(target_id_leave)
        {
            t.set_drop_indicator(None);
        }
    });

    let s_drop = Rc::downgrade(state);
    let target_tab_id = id;
    drop_target.connect_drop(move |_, value, x, _| {
        let Some(state) = s_drop.upgrade() else {
            return false;
        };
        let insert_before = state
            .tab_by_id(target_tab_id)
            .is_some_and(|t| x < f64::from(t.header_box.width().max(1)) / 2.0);
        for t in state.tabs.borrow().iter() {
            t.set_drop_indicator(None);
            t.header_box.remove_css_class("dragging");
        }
        let Ok(source_id) = value.get::<u64>() else {
            return false;
        };
        if source_id == target_tab_id {
            return false;
        }
        reorder_tabs_exact(&state, source_id, target_tab_id, insert_before);
        true
    });
    tab.header_box.add_controller(drop_target);

    // Hover over any blue link -> pointing hand cursor; everywhere else -> normal text I-beam.
    let link_motion = gtk4::EventControllerMotion::new();
    link_motion.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let t_hover = Rc::downgrade(&tab);
    link_motion.connect_motion(move |_, x, y| {
        let Some(tab) = t_hover.upgrade() else {
            return;
        };
        let (bx, by) =
            tab.view
                .window_to_buffer_coords(gtk4::TextWindowType::Widget, x as i32, y as i32);
        let on_link = tab
            .view
            .iter_at_location(bx, by)
            .is_some_and(|iter| tab.md_tags.url_at_iter(&tab.buffer, &iter).is_some());
        tab.view
            .set_cursor_from_name(Some(if on_link { "pointer" } else { "text" }));
    });
    tab.view.add_controller(link_motion);

    // Single left-click directly on any link opens it safely in the browser
    // (ignores drags/selections and Shift+Click so editing text still works naturally).
    let link_click = gtk4::GestureClick::new();
    link_click.set_propagation_phase(gtk4::PropagationPhase::Capture);
    link_click.set_button(gdk::BUTTON_PRIMARY);
    let press_pos = Rc::new(Cell::new((0.0f64, 0.0f64)));
    let pp_set = press_pos.clone();
    let t_clear_pending = Rc::downgrade(&tab);
    link_click.connect_pressed(move |_, _, x, y| {
        pp_set.set((x, y));
        if let Some(tab) = t_clear_pending.upgrade() {
            tab.pending_bold.set(false);
            tab.pending_italic.set(false);
        }
    });
    let s_link = Rc::downgrade(state);
    let t_link = Rc::downgrade(&tab);
    link_click.connect_released(move |gesture, n_press, x, y| {
        if n_press != 1 {
            return;
        }
        let (px, py) = press_pos.get();
        if (x - px).abs() + (y - py).abs() > 4.0 {
            return;
        }
        if gesture
            .current_event_state()
            .contains(gdk::ModifierType::SHIFT_MASK)
        {
            return;
        }
        let (Some(state), Some(tab)) = (s_link.upgrade(), t_link.upgrade()) else {
            return;
        };
        if tab.buffer.has_selection() {
            return;
        }
        let (bx, by) =
            tab.view
                .window_to_buffer_coords(gtk4::TextWindowType::Widget, x as i32, y as i32);
        let Some(iter) = tab.view.iter_at_location(bx, by) else {
            return;
        };
        if let Some(url) = tab.md_tags.url_at_iter(&tab.buffer, &iter)
            && let Err(e) = gio::AppInfo::launch_default_for_uri(&url, gio::AppLaunchContext::NONE)
        {
            state.show_toast(&format!("Could not open link: {e}"));
        }
    });
    tab.view.add_controller(link_click);

    // Buffer change handler: title, dirty indicator, autosave, stats, local spell check, live Markdown styling.
    let state_weak = Rc::downgrade(state);
    let tab_weak = Rc::downgrade(&tab);
    tab.buffer.connect_changed(move |_| {
        if let (Some(state), Some(tab)) = (state_weak.upgrade(), tab_weak.upgrade()) {
            if !tab.suppress_dirty.get() {
                tab.needs_db_save.set(true);
                if tab.external_file.borrow().is_some() {
                    tab.set_dirty(true);
                }
                state.schedule_autosave();
            }
            tab.refresh_title();
            tab.refresh_markdown_styles();
            schedule_stats_refresh(&state, &tab);
            if state.spell_check_enabled.get() {
                schedule_spell_check(&state, &tab);
            }
        }
    });

    let state_weak = Rc::downgrade(state);
    let tab_weak = Rc::downgrade(&tab);
    tab.buffer.connect_cursor_position_notify(move |_| {
        if let (Some(state), Some(tab)) = (state_weak.upgrade(), tab_weak.upgrade())
            && state.active_tab().is_some_and(|active| active.id == tab.id)
        {
            state.update_status_cursor(&tab);
            state.update_selection_display(&tab);
        }
    });

    let state_weak = Rc::downgrade(state);
    let tab_weak = Rc::downgrade(&tab);
    tab.buffer.connect_has_selection_notify(move |_| {
        if let (Some(state), Some(tab)) = (state_weak.upgrade(), tab_weak.upgrade())
            && state.active_tab().is_some_and(|active| active.id == tab.id)
        {
            state.update_selection_display(&tab);
        }
    });

    let state_weak = Rc::downgrade(state);
    let tab_weak = Rc::downgrade(&tab);
    tab.buffer.connect_can_undo_notify(move |_| {
        if let (Some(state), Some(tab)) = (state_weak.upgrade(), tab_weak.upgrade())
            && state.active_tab().is_some_and(|active| active.id == tab.id)
        {
            state.sync_undo_redo_actions();
        }
    });

    let state_weak = Rc::downgrade(state);
    let tab_weak = Rc::downgrade(&tab);
    tab.buffer.connect_can_redo_notify(move |_| {
        if let (Some(state), Some(tab)) = (state_weak.upgrade(), tab_weak.upgrade())
            && state.active_tab().is_some_and(|active| active.id == tab.id)
        {
            state.sync_undo_redo_actions();
        }
    });

    state.tabs.borrow_mut().push(tab.clone());
    state.rebuild_tabs_box();
    state.tab_view.set_selected_page(&tab.page);
    state.sync_tab_headers();
    state.scroll_tab_into_view(&tab);

    state.update_status_cursor(&tab);
    state.update_status_stats(tab.stats.get());
    state.update_status_file_info(&tab);
    state.update_selection_display(&tab);
    state.sync_undo_redo_actions();

    tab
}

pub(crate) fn duplicate_tab(state: &Rc<WindowState>, tab_id: u64) {
    let Some(src) = state.tab_by_id(tab_id) else {
        return;
    };
    let text = src.full_text();
    let title = format!("{} (copy)", src.current_title());
    let tags = src.tags.borrow().clone();
    let eol = src.preferred_line_ending.get();

    let new_tab = create_tab(state);
    new_tab.preferred_line_ending.set(eol);
    new_tab.load_text_clean(&text);
    new_tab.set_custom_title(Some(title));
    *new_tab.tags.borrow_mut() = tags;
    new_tab.needs_db_save.set(true);
    let stats = compute_stats(&text);
    new_tab.stats.set(stats);
    state.update_status_stats(stats);
    state.update_status_file_info(&new_tab);
    state.schedule_autosave();
    new_tab.view.grab_focus();
}

fn open_selected_link(state: &Rc<WindowState>) {
    let Some(tab) = state.active_tab() else {
        return;
    };
    let selection = tab
        .buffer
        .selection_bounds()
        .map(|(s, e)| tab.buffer.text(&s, &e, true).to_string());
    let cursor = tab.buffer.iter_at_mark(&tab.buffer.get_insert());
    let col = cursor.line_offset().max(0) as usize;
    let line = tab
        .buffer
        .iter_at_line(cursor.line())
        .map(|ls| {
            let mut le = ls;
            if !le.ends_line() {
                le.forward_to_line_end();
            }
            // Include hidden Markdown link URL markers when extracting link.
            tab.buffer.text(&ls, &le, true).to_string()
        })
        .unwrap_or_default();

    let Some(url) = link_util::extract_link(selection.as_deref(), &line, col) else {
        state.show_toast("No http:// or https:// link selected or under cursor.");
        return;
    };
    if let Err(e) = gio::AppInfo::launch_default_for_uri(&url, gio::AppLaunchContext::NONE) {
        state.show_toast(&format!("Could not open link: {e}"));
    }
}

fn compute_reorder_index(
    from_idx: usize,
    target_idx: usize,
    insert_before: bool,
) -> usize {
    let raw_insert = if insert_before {
        target_idx
    } else {
        target_idx + 1
    };
    if from_idx < raw_insert {
        raw_insert - 1
    } else {
        raw_insert
    }
}

fn reorder_tabs_exact(
    state: &Rc<WindowState>,
    source_id: u64,
    target_id: u64,
    insert_before: bool,
) {
    let mut tabs = state.tabs.borrow_mut();
    let Some(from_idx) = tabs.iter().position(|t| t.id == source_id) else {
        return;
    };
    let Some(target_idx) = tabs.iter().position(|t| t.id == target_id) else {
        return;
    };
    let dest_idx = compute_reorder_index(from_idx, target_idx, insert_before);
    if dest_idx == from_idx {
        return;
    }
    let moved = tabs.remove(from_idx);
    // Keep pinned/unpinned grouping consistent when dropping across the pin boundary.
    let target_pinned = tabs
        .iter()
        .find(|t| t.id == target_id)
        .is_some_and(|t| t.is_pinned.get());
    moved.set_pinned(target_pinned);
    state.tab_view.reorder_page(&moved.page, dest_idx as i32);
    tabs.insert(dest_idx, moved);
    drop(tabs);
    state.rebuild_tabs_box();
    state.schedule_autosave();
}

fn schedule_stats_refresh(state: &Rc<WindowState>, tab: &Rc<NoteTab>) {
    let next_gen = tab.stats_generation.get().wrapping_add(1);
    tab.stats_generation.set(next_gen);

    if let Some(source_id) = state.pending_stats_source.borrow_mut().take() {
        source_id.remove();
    }

    let approx_chars = tab.buffer.char_count();
    if approx_chars < STATS_ASYNC_THRESHOLD_CHARS {
        let text = tab.full_text();
        let stats = compute_stats(&text);
        tab.stats.set(stats);
        if state.active_tab().is_some_and(|active| active.id == tab.id) {
            state.update_status_stats(stats);
            state.update_selection_display(tab);
        }
        return;
    }

    let state_weak = Rc::downgrade(state);
    let tab_weak = Rc::downgrade(tab);
    let source_id = glib::timeout_add_local_once(
        Duration::from_millis(STATS_DEBOUNCE_MS as u64),
        move || {
            let (Some(state), Some(tab)) = (state_weak.upgrade(), tab_weak.upgrade()) else {
                return;
            };
            state.pending_stats_source.borrow_mut().take();
            if tab.stats_generation.get() != next_gen {
                return;
            }
            let text = tab.full_text();
            let state_weak2 = Rc::downgrade(&state);
            let tab_weak2 = Rc::downgrade(&tab);
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || compute_stats(&text)).await;
                if let (Ok(stats), Some(state), Some(tab)) =
                    (result, state_weak2.upgrade(), tab_weak2.upgrade())
                    && tab.stats_generation.get() == next_gen
                {
                    tab.stats.set(stats);
                    if state.active_tab().is_some_and(|active| active.id == tab.id) {
                        state.update_status_stats(stats);
                        state.update_selection_display(&tab);
                    }
                }
            });
        },
    );
    *state.pending_stats_source.borrow_mut() = Some(source_id);
}

fn schedule_spell_check(state: &Rc<WindowState>, tab: &Rc<NoteTab>) {
    let Some(backend) = spellcheck::detect_backend() else {
        return;
    };
    let next_gen = tab.spell_generation.get().wrapping_add(1);
    tab.spell_generation.set(next_gen);

    if let Some(src) = state.pending_spell_source.borrow_mut().take() {
        src.remove();
    }
    let state_weak = Rc::downgrade(state);
    let tab_weak = Rc::downgrade(tab);
    let src = glib::timeout_add_local_once(Duration::from_millis(SPELL_DEBOUNCE_MS), move || {
        let (Some(state), Some(tab)) = (state_weak.upgrade(), tab_weak.upgrade()) else {
            return;
        };
        state.pending_spell_source.borrow_mut().take();
        if !state.spell_check_enabled.get() || tab.spell_generation.get() != next_gen {
            return;
        }
        // Skip spell-check on massive pastes (> 200k chars) to stay fast.
        if tab.buffer.char_count() > 200_000 {
            return;
        }
        let text = tab.full_text();
        let tab_weak2 = Rc::downgrade(&tab);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let bad = spellcheck::find_misspelled_words(&text, backend);
                spellcheck::locate_word_spans(&text, &bad)
            })
            .await;
            if let (Ok(spans), Some(tab)) = (result, tab_weak2.upgrade())
                && tab.spell_generation.get() == next_gen
            {
                tab.apply_spell_spans(&spans);
            }
        });
    });
    *state.pending_spell_source.borrow_mut() = Some(src);
}

fn connect_tab_view_signals(state: &Rc<WindowState>) {
    let state_weak = Rc::downgrade(state);
    state.tab_view.connect_selected_page_notify(move |tv| {
        let Some(state) = state_weak.upgrade() else {
            return;
        };
        state.sync_tab_headers();
        if let Some(page) = tv.selected_page()
            && let Some(tab) = state.tab_for_page(&page)
        {
            state.update_status_cursor(&tab);
            state.update_status_stats(tab.stats.get());
            state.update_status_file_info(&tab);
            state.update_selection_display(&tab);
            state.sync_undo_redo_actions();
            state.scroll_tab_into_view(&tab);
            tab.view.grab_focus();
        }
    });

    let state_weak = Rc::downgrade(state);
    state.tab_view.connect_close_page(move |tv, page| {
        let Some(state) = state_weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if !state.suppress_tab_close_db.get() {
            state.autosave_all_now();
            if let Some(tab) = state.tab_for_page(page)
                && let Some(note_id) = tab.note_id.get()
                && let Some(store) = state.store.borrow().as_ref()
            {
                // Closing a tab keeps the note in the database and pushes it to Ctrl+Shift+T!
                let _ = store.mark_tab_closed(note_id);
            }
        }
        state.tabs.borrow_mut().retain(|t| &t.page != page);
        tv.close_page_finish(page, true);
        state.rebuild_tabs_box();
        if !state.suppress_tab_close_db.get() && tv.n_pages() == 0 && state.is_unlocked() {
            let tab = create_tab(&state);
            tab.view.grab_focus();
        }
        glib::Propagation::Stop
    });
}

fn connect_theme_observer(state: &Rc<WindowState>) {
    let style_manager = adw::StyleManager::default();
    let state_weak = Rc::downgrade(state);
    style_manager.connect_dark_notify(move |_| {
        if let Some(state) = state_weak.upgrade() {
            state.sync_theme_appearance();
        }
    });
}

fn add_buf_action(
    win: &adw::ApplicationWindow,
    state: &Rc<WindowState>,
    name: &str,
    handler: impl Fn(&sourceview5::Buffer) + 'static,
) {
    let action = gio::SimpleAction::new(name, None);
    let s = Rc::downgrade(state);
    action.connect_activate(move |_, _| {
        if let Some(state) = s.upgrade()
            && state.is_unlocked()
            && let Some(tab) = state.active_tab()
        {
            handler(&tab.buffer);
        }
    });
    win.add_action(&action);
}

fn add_win_action(
    win: &adw::ApplicationWindow,
    state: &Rc<WindowState>,
    name: &str,
    handler: impl Fn(&Rc<WindowState>) + 'static,
) {
    let action = gio::SimpleAction::new(name, None);
    let s = Rc::downgrade(state);
    action.connect_activate(move |_, _| {
        if let Some(state) = s.upgrade() {
            handler(&state);
        }
    });
    win.add_action(&action);
}

fn register_actions(state: &Rc<WindowState>, app: &adw::Application) {
    let win = &state.window;

    add_win_action(win, state, "new-tab", |s| {
        if s.is_unlocked() {
            let tab = create_tab(s);
            tab.view.grab_focus();
        }
    });
    add_win_action(win, state, "reopen-tab", |s| {
        if !s.is_unlocked() {
            return;
        }
        let popped = s
            .store
            .borrow()
            .as_ref()
            .and_then(|st| st.pop_last_closed_note().ok().flatten());
        if let Some(note_id) = popped {
            open_note_by_id(s, note_id, None);
        } else {
            s.show_toast("No closed tabs to reopen.");
        }
    });
    add_win_action(win, state, "notes-list", |s| {
        if s.is_unlocked() {
            show_notes_list_dialog(s);
        }
    });
    add_win_action(win, state, "quick-switch", |s| {
        if s.is_unlocked() {
            show_quick_switcher(s);
        }
    });
    add_win_action(win, state, "focus-mode", |s| {
        if s.is_unlocked() {
            s.toggle_focus_mode();
        }
    });
    add_win_action(win, state, "show-shortcuts", |s| {
        show_shortcuts_dialog(&s.window);
    });
    add_win_action(win, state, "show-stats", |s| {
        if s.is_unlocked() {
            show_stats_popover(s);
        }
    });
    add_win_action(win, state, "open-file", |s| {
        if s.is_unlocked() {
            show_open_file_dialog(s);
        }
    });
    add_win_action(win, state, "save-file", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            save_tab(s, tab.id);
        }
    });
    add_win_action(win, state, "save-file-as", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            prompt_save_tab_as(s, tab.id);
        }
    });
    add_win_action(win, state, "copy-to-notes", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            copy_tab_into_notes(s, tab.id);
        }
    });
    add_win_action(win, state, "print", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            let font = s.font_family.borrow().clone();
            print_tab(&s.window, &tab, &font);
        }
    });
    add_win_action(win, state, "close-tab", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            s.tab_view.close_page(&tab.page);
        }
    });
    add_win_action(win, state, "lock-vault", |s| s.lock_vault());
    add_win_action(win, state, "open-settings", |s| {
        if s.is_unlocked() {
            show_settings_dialog(s);
        }
    });

    let s = Rc::downgrade(state);
    state.close_other_action.connect_activate(move |_, _| {
        if let Some(state) = s.upgrade()
            && let Some(keep) = state.active_tab()
        {
            show_close_other_tabs_dialog(&state, keep.id);
        }
    });
    win.add_action(&state.close_other_action);

    let s = Rc::downgrade(state);
    state.close_all_action.connect_activate(move |_, _| {
        if let Some(state) = s.upgrade() {
            show_close_all_tabs_dialog(&state);
        }
    });
    win.add_action(&state.close_all_action);

    add_win_action(win, state, "rename-tab", |s| {
        if s.is_unlocked() {
            let target = s.active_tab();
            show_rename_dialog(s, target);
        }
    });
    add_win_action(win, state, "reset-tab-title", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            tab.set_custom_title(None);
        }
    });
    add_win_action(win, state, "open-link", open_selected_link);
    add_win_action(win, state, "next-tab", |s| cycle_tab(s, 1));
    add_win_action(win, state, "prev-tab", |s| cycle_tab(s, -1));

    // Find / Replace / Go to Line / Search All Notes
    add_win_action(win, state, "find", |s| {
        if s.is_unlocked() {
            s.find_bar.show(false);
        }
    });
    add_win_action(win, state, "replace", |s| {
        if s.is_unlocked() {
            s.find_bar.show(true);
        }
    });
    add_win_action(win, state, "find-next", |s| {
        if s.is_unlocked() {
            find_bar::jump_match(s, true);
        }
    });
    add_win_action(win, state, "find-prev", |s| {
        if s.is_unlocked() {
            find_bar::jump_match(s, false);
        }
    });
    add_win_action(win, state, "goto-line", |s| {
        if s.is_unlocked() {
            find_bar::show_go_to_line_dialog(s);
        }
    });
    add_win_action(win, state, "search-all", |s| {
        if s.is_unlocked() {
            find_bar::show_search_all_notes_dialog(s);
        }
    });

    // Edit actions (Undo/Redo dynamically enabled only when history is available & editable)
    let s_undo = Rc::downgrade(state);
    state.undo_action.connect_activate(move |_, _| {
        if let Some(state) = s_undo.upgrade()
            && state.is_unlocked()
            && let Some(tab) = state.active_tab()
            && !tab.is_readonly.get()
            && tab.buffer.can_undo()
        {
            tab.buffer.undo();
            state.sync_undo_redo_actions();
        }
    });
    win.add_action(&state.undo_action);

    let s_redo = Rc::downgrade(state);
    state.redo_action.connect_activate(move |_, _| {
        if let Some(state) = s_redo.upgrade()
            && state.is_unlocked()
            && let Some(tab) = state.active_tab()
            && !tab.is_readonly.get()
            && tab.buffer.can_redo()
        {
            tab.buffer.redo();
            state.sync_undo_redo_actions();
        }
    });
    win.add_action(&state.redo_action);
    add_win_action(win, state, "cut", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            let clipboard = tab.view.clipboard();
            tab.buffer.cut_clipboard(&clipboard, true);
            s.schedule_clipboard_clear();
        }
    });
    add_win_action(win, state, "copy", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            let clipboard = tab.view.clipboard();
            tab.buffer.copy_clipboard(&clipboard);
            s.schedule_clipboard_clear();
        }
    });
    add_win_action(win, state, "paste", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            let clipboard = tab.view.clipboard();
            tab.buffer.paste_clipboard(&clipboard, None, true);
        }
    });
    add_buf_action(win, state, "select-all", |buf| {
        let start = buf.start_iter();
        let end = buf.end_iter();
        buf.select_range(&start, &end);
    });
    add_buf_action(win, state, "insert-datetime", |buf| {
        if let Ok(now) = glib::DateTime::now_local()
            && let Ok(formatted) = now.format("%Y-%m-%d %H:%M:%S")
        {
            buf.insert_at_cursor(&formatted);
        }
    });

    // Markdown plain-text formatting actions (lossless text + live GtkTextTag overlay, respects read-only)
    let add_fmt_action = |name: &str, handler: fn(&sourceview5::Buffer)| {
        add_win_action(win, state, name, move |s| {
            if s.is_unlocked()
                && let Some(tab) = s.active_tab()
            {
                if tab.is_readonly.get() {
                    s.show_toast("Note is read-only.");
                    return;
                }
                handler(&tab.buffer);
                tab.refresh_markdown_styles();
                s.update_fmt_toolbar(&tab);
                tab.view.grab_focus();
            }
        });
    };
    add_fmt_action("fmt-h1", |b| crate::md_format::set_heading_on_buffer(b, 1));
    add_fmt_action("fmt-h2", |b| crate::md_format::set_heading_on_buffer(b, 2));
    add_fmt_action("fmt-h3", |b| crate::md_format::set_heading_on_buffer(b, 3));
    add_fmt_action("fmt-normal", |b| crate::md_format::set_heading_on_buffer(b, 0));
    add_win_action(win, state, "fmt-bold", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            if tab.is_readonly.get() {
                s.show_toast("Note is read-only.");
                return;
            }
            crate::md_format::toggle_inline_on_tab(&tab, "**");
            tab.refresh_markdown_styles();
            s.update_fmt_toolbar(&tab);
            tab.view.grab_focus();
        }
    });
    add_win_action(win, state, "fmt-italic", |s| {
        if s.is_unlocked()
            && let Some(tab) = s.active_tab()
        {
            if tab.is_readonly.get() {
                s.show_toast("Note is read-only.");
                return;
            }
            crate::md_format::toggle_inline_on_tab(&tab, "*");
            tab.refresh_markdown_styles();
            s.update_fmt_toolbar(&tab);
            tab.view.grab_focus();
        }
    });
    add_fmt_action("fmt-strike", |b| crate::md_format::toggle_inline_on_buffer(b, "~~"));
    add_fmt_action("fmt-code", |b| crate::md_format::toggle_inline_on_buffer(b, "`"));
    add_fmt_action("fmt-clear", crate::md_format::clear_formatting_on_buffer);
    add_win_action(win, state, "fmt-link", |s| {
        if s.is_unlocked() {
            crate::md_format::show_insert_link_dialog(s);
        }
    });

    // Smart lists & formatting
    add_buf_action(win, state, "list-bullet", |b| {
        editor_ops::toggle_list(b, ListKind::Bullet);
    });
    add_buf_action(win, state, "list-numbered", |b| {
        editor_ops::toggle_list(b, ListKind::Numbered);
    });
    add_buf_action(win, state, "list-checklist", |b| {
        editor_ops::toggle_list(b, ListKind::Checklist);
    });
    add_buf_action(win, state, "list-toggle-done", editor_ops::toggle_done);
    add_buf_action(win, state, "list-renumber", editor_ops::renumber_buffer_lists);
    add_buf_action(win, state, "indent-lines", editor_ops::indent_selection);
    add_buf_action(win, state, "outdent-lines", editor_ops::outdent_selection);
    add_buf_action(
        win,
        state,
        "duplicate-line",
        editor_ops::duplicate_line_or_selection,
    );
    add_buf_action(win, state, "move-line-up", |b| {
        editor_ops::move_selected_lines(b, -1);
    });
    add_buf_action(win, state, "move-line-down", |b| {
        editor_ops::move_selected_lines(b, 1);
    });
    add_buf_action(win, state, "insert-divider", editor_ops::insert_divider);
    add_buf_action(win, state, "sort-lines-asc", |b| {
        editor_ops::sort_selected_lines(b, true);
    });
    add_buf_action(win, state, "sort-lines-desc", |b| {
        editor_ops::sort_selected_lines(b, false);
    });
    add_buf_action(win, state, "trim-spaces", editor_ops::trim_spaces);
    add_buf_action(win, state, "remove-blank-lines", editor_ops::strip_blank_lines);
    add_buf_action(win, state, "case-upper", editor_ops::convert_case_upper);
    add_buf_action(win, state, "case-lower", editor_ops::convert_case_lower);
    add_buf_action(win, state, "case-title", editor_ops::convert_case_title);

    // View toggles
    let s = Rc::downgrade(state);
    state.wrap_action.connect_change_state(move |action, value| {
        if let (Some(state), Some(enabled)) = (s.upgrade(), value.and_then(|v| v.get::<bool>())) {
            action.set_state(&enabled.to_variant());
            state.word_wrap.set(enabled);
            state.save_setting("word_wrap", if enabled { "1" } else { "0" });
            for tab in state.tabs.borrow().iter() {
                tab.apply_word_wrap(enabled);
            }
        }
    });
    win.add_action(&state.wrap_action);

    let s = Rc::downgrade(state);
    state
        .line_numbers_action
        .connect_change_state(move |action, value| {
            if let (Some(state), Some(enabled)) = (s.upgrade(), value.and_then(|v| v.get::<bool>()))
            {
                action.set_state(&enabled.to_variant());
                state.line_numbers.set(enabled);
                state.save_setting("line_numbers", if enabled { "1" } else { "0" });
                for tab in state.tabs.borrow().iter() {
                    tab.apply_line_numbers(enabled);
                }
            }
        });
    win.add_action(&state.line_numbers_action);

    add_win_action(win, state, "zoom-in", |s| {
        let next = clamp_zoom(s.zoom_percent.get() as i32 + ZOOM_STEP_PERCENT as i32);
        s.zoom_percent.set(next.min(MAX_ZOOM_PERCENT));
        s.apply_editor_css();
    });
    add_win_action(win, state, "zoom-out", |s| {
        let next = clamp_zoom(s.zoom_percent.get() as i32 - ZOOM_STEP_PERCENT as i32);
        s.zoom_percent.set(next.max(MIN_ZOOM_PERCENT));
        s.apply_editor_css();
    });
    add_win_action(win, state, "zoom-reset", |s| {
        s.zoom_percent.set(100);
        s.apply_editor_css();
    });

    add_win_action(win, state, "toggle-line-ending", |s| {
        if let Some(tab) = s.active_tab() {
            let current = tab.stats.get().line_ending;
            let next = match current {
                LineEnding::Lf => LineEnding::Crlf,
                LineEnding::Crlf | LineEnding::Mixed => LineEnding::Lf,
            };
            tab.preferred_line_ending.set(next);
            let text = tab.full_text();
            if text.contains('\n') || text.contains('\r') {
                let converted = convert_line_endings(&text, next);
                tab.buffer.begin_user_action();
                tab.buffer.set_text(&converted);
                tab.buffer.end_user_action();
            } else {
                let mut stats = tab.stats.get();
                stats.line_ending = next;
                tab.stats.set(stats);
                s.update_status_stats(stats);
            }
        }
    });

    let s = Rc::downgrade(state);
    state.theme_action.connect_change_state(move |action, value| {
        if let (Some(state), Some(theme_str)) =
            (s.upgrade(), value.and_then(|v| v.get::<String>()))
        {
            let choice = ThemeChoice::from_str(&theme_str);
            action.set_state(&choice.as_str().to_variant());
            state.apply_theme(choice);
        }
    });
    win.add_action(&state.theme_action);

    add_win_action(win, state, "fullscreen", |s| {
        if s.window.is_fullscreen() {
            s.window.unfullscreen();
        } else {
            s.window.fullscreen();
        }
    });
    add_win_action(win, state, "about", |s| show_about_dialog(&s.window));

    // Full keyboard shortcut map from specification.
    app.set_accels_for_action("win.new-tab", &["<Ctrl>n"]);
    app.set_accels_for_action("win.quick-switch", &["<Ctrl>k"]);
    app.set_accels_for_action("win.notes-list", &["<Ctrl><Shift>o"]);
    app.set_accels_for_action("win.focus-mode", &["<Ctrl><Shift>j"]);
    app.set_accels_for_action("win.show-shortcuts", &["F1"]);
    app.set_accels_for_action("win.close-tab", &["<Ctrl>w"]);
    app.set_accels_for_action("win.reopen-tab", &["<Ctrl><Shift>t"]);
    app.set_accels_for_action(
        "win.next-tab",
        &["<Ctrl>Tab", "<Ctrl><Alt>Right", "<Ctrl>Page_Down"],
    );
    app.set_accels_for_action(
        "win.prev-tab",
        &[
            "<Ctrl><Shift>Tab",
            "<Ctrl>ISO_Left_Tab",
            "<Ctrl><Alt>Left",
            "<Ctrl>Page_Up",
        ],
    );
    app.set_accels_for_action("win.open-link", &["<Ctrl><Shift>u"]);
    app.set_accels_for_action("win.open-file", &["<Ctrl>o"]);
    app.set_accels_for_action("win.save-file", &["<Ctrl>s"]);
    app.set_accels_for_action("win.save-file-as", &["<Ctrl><Shift>s"]);
    app.set_accels_for_action("win.undo", &["<Ctrl>z"]);
    app.set_accels_for_action("win.redo", &["<Ctrl>y", "<Ctrl><Shift>z"]);
    app.set_accels_for_action("win.cut", &["<Ctrl>x"]);
    app.set_accels_for_action("win.copy", &["<Ctrl>c"]);
    app.set_accels_for_action("win.paste", &["<Ctrl>v"]);
    app.set_accels_for_action("win.select-all", &["<Ctrl>a"]);
    app.set_accels_for_action("win.find", &["<Ctrl>f"]);
    app.set_accels_for_action("win.replace", &["<Ctrl>h"]);
    app.set_accels_for_action("win.find-next", &["F3"]);
    app.set_accels_for_action("win.find-prev", &["<Shift>F3"]);
    app.set_accels_for_action("win.search-all", &["<Ctrl><Shift>f"]);
    app.set_accels_for_action("win.goto-line", &["<Ctrl>g"]);
    app.set_accels_for_action("win.insert-datetime", &["F5"]);
    app.set_accels_for_action("win.fmt-bold", &["<Ctrl>b"]);
    app.set_accels_for_action("win.fmt-italic", &["<Ctrl>i"]);
    app.set_accels_for_action("win.fmt-link", &["<Ctrl><Shift>l"]);
    app.set_accels_for_action("win.fmt-clear", &["<Ctrl><Shift>backslash"]);
    app.set_accels_for_action("win.fmt-h1", &["<Ctrl><Alt>1"]);
    app.set_accels_for_action("win.fmt-h2", &["<Ctrl><Alt>2"]);
    app.set_accels_for_action("win.fmt-h3", &["<Ctrl><Alt>3"]);
    app.set_accels_for_action("win.fmt-normal", &["<Ctrl><Alt>0"]);
    app.set_accels_for_action("win.list-bullet", &["<Ctrl><Alt>b"]);
    app.set_accels_for_action("win.list-numbered", &["<Ctrl><Alt>n"]);
    app.set_accels_for_action("win.list-checklist", &["<Ctrl><Alt>c"]);
    app.set_accels_for_action("win.list-toggle-done", &["<Ctrl>Return"]);
    app.set_accels_for_action("win.duplicate-line", &["<Ctrl>d"]);
    app.set_accels_for_action("win.zoom-in", &["<Ctrl>plus", "<Ctrl>equal", "<Ctrl>KP_Add"]);
    app.set_accels_for_action("win.zoom-out", &["<Ctrl>minus", "<Ctrl>KP_Subtract"]);
    app.set_accels_for_action("win.zoom-reset", &["<Ctrl>0", "<Ctrl>KP_0"]);
    app.set_accels_for_action("win.lock-vault", &["<Ctrl>l"]);
    app.set_accels_for_action("win.print", &["<Ctrl>p"]);
    app.set_accels_for_action("win.open-settings", &["<Ctrl>comma"]);
    app.set_accels_for_action("win.fullscreen", &["F11"]);
    app.set_accels_for_action("app.quit", &["<Ctrl>q"]);
}

fn cycle_tab(state: &Rc<WindowState>, delta: i32) {
    let count = state.tab_view.n_pages();
    if count <= 1 {
        return;
    }
    let Some(current) = state.tab_view.selected_page() else {
        return;
    };
    let pos = state.tab_view.page_position(&current);
    let next = (pos + delta).rem_euclid(count);
    let target = state.tab_view.nth_page(next);
    state.tab_view.set_selected_page(&target);
}

fn show_stats_popover(state: &Rc<WindowState>) {
    let Some(tab) = state.active_tab() else {
        return;
    };
    let text = tab.full_text();
    let d = compute_detailed_stats(&text);
    let popover = gtk4::Popover::builder().autohide(true).build();
    let grid = gtk4::Grid::new();
    grid.add_css_class("progopad-stats-popover");
    grid.set_row_spacing(6);
    grid.set_column_spacing(22);

    let rows = [
        ("Lines", d.lines.to_string()),
        ("Paragraphs", d.paragraphs.to_string()),
        ("Words", d.words.to_string()),
        ("Characters (graphemes)", d.chars.to_string()),
        ("UTF-8 Size", format_byte_size(d.utf8_bytes)),
        ("Est. Reading Time", format_reading_time(d.reading_time_secs)),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        let kl = gtk4::Label::new(Some(k));
        kl.set_xalign(0.0);
        kl.add_css_class("dim-label");
        let vl = gtk4::Label::new(Some(v));
        vl.set_xalign(1.0);
        grid.attach(&kl, 0, i as i32, 1, 1);
        grid.attach(&vl, 1, i as i32, 1, 1);
    }

    popover.set_child(Some(&grid));
    popover.set_parent(&state.counts_btn);
    popover.connect_closed(|p| {
        let pw = p.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(p) = pw.upgrade()
                && p.parent().is_some()
            {
                p.unparent();
            }
        });
    });
    popover.popup();
}

fn show_about_dialog(parent: &adw::ApplicationWindow) {
    let dialog = adw::AboutDialog::builder()
        .application_name("Lx Notepad")
        .application_icon("com.progomon.LxNotepad")
        .developer_name("Progomon · eyaqubali")
        .version(env!("CARGO_PKG_VERSION"))
        .website("https://progomon.com")
        .developers(["eyaqubali https://eyaqubali.com"])
        .copyright("© 2026 Progomon — Developed by eyaqubali")
        .license_type(gtk4::License::MitX11)
        .comments(
            "Lx Notepad by Progomon — a secure, offline plain-text notes app for any Linux user.\n\
             Encrypted with SQLCipher, Argon2id, and XChaCha20-Poly1305.\n\
             Progomon: https://progomon.com  ·  Developer: https://eyaqubali.com",
        )
        .build();
    dialog.add_link("Progomon Website", "https://progomon.com");
    dialog.add_link("Developer (eyaqubali)", "https://eyaqubali.com");
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_choice_roundtrip() {
        assert_eq!(ThemeChoice::from_str("system"), ThemeChoice::System);
        assert_eq!(ThemeChoice::from_str("light"), ThemeChoice::Light);
        assert_eq!(ThemeChoice::from_str("dark"), ThemeChoice::Dark);
        assert_eq!(ThemeChoice::from_str("unknown"), ThemeChoice::System);
        assert_eq!(ThemeChoice::System.as_str(), "system");
        assert_eq!(ThemeChoice::Light.as_str(), "light");
        assert_eq!(ThemeChoice::Dark.as_str(), "dark");
    }

    #[test]
    fn stateful_theme_action_updates_on_activate() {
        let action = gio::SimpleAction::new_stateful(
            "theme",
            Some(glib::VariantTy::STRING),
            &"system".to_variant(),
        );
        action.connect_change_state(|act, value| {
            if let Some(theme_str) = value.and_then(|v| v.get::<String>()) {
                let choice = ThemeChoice::from_str(&theme_str);
                act.set_state(&choice.as_str().to_variant());
            }
        });

        action.activate(Some(&"dark".to_variant()));
        assert_eq!(
            action.state().and_then(|v| v.get::<String>()).as_deref(),
            Some("dark")
        );
        action.activate(Some(&"light".to_variant()));
        assert_eq!(
            action.state().and_then(|v| v.get::<String>()).as_deref(),
            Some("light")
        );
        action.activate(Some(&"system".to_variant()));
        assert_eq!(
            action.state().and_then(|v| v.get::<String>()).as_deref(),
            Some("system")
        );
    }

    #[test]
    fn stateful_bool_action_toggles_on_activate() {
        let action = gio::SimpleAction::new_stateful("word-wrap", None, &true.to_variant());
        action.connect_change_state(|act, value| {
            if let Some(enabled) = value.and_then(|v| v.get::<bool>()) {
                act.set_state(&enabled.to_variant());
            }
        });

        action.activate(None);
        assert_eq!(action.state().and_then(|v| v.get::<bool>()), Some(false));
        action.activate(None);
        assert_eq!(action.state().and_then(|v| v.get::<bool>()), Some(true));
    }

    #[test]
    fn exact_tab_reorder_indices() {
        // Tabs: [A(0), B(1), C(2)]
        assert_eq!(compute_reorder_index(0, 2, false), 2); // A after C -> [B, C, A]
        assert_eq!(compute_reorder_index(0, 2, true), 1);  // A before C -> [B, A, C]
        assert_eq!(compute_reorder_index(2, 0, true), 0);  // C before A -> [C, A, B]
        assert_eq!(compute_reorder_index(2, 0, false), 1); // C after A -> [A, C, B]
        assert_eq!(compute_reorder_index(1, 0, false), 1); // B after A -> unchanged
    }
}
