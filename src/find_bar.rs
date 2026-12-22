//! Inline Find & Replace bar, Go to Line dialog, and Search Across All Notes dialog.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4::{gdk, glib};
use libadwaita as adw;

use crate::search::{SearchOptions, find_all_matches, find_next_match, replace_all_matches};
use crate::window::{WindowState, open_note_by_id};

pub struct FindBar {
    pub container: gtk4::Revealer,
    pub find_entry: gtk4::Entry,
    pub replace_row: gtk4::Box,
    pub replace_entry: gtk4::Entry,
    pub status_label: gtk4::Label,
    pub case_btn: gtk4::ToggleButton,
    pub word_btn: gtk4::ToggleButton,
    pub regex_btn: gtk4::ToggleButton,
    pub replace_toggle: gtk4::ToggleButton,
    pub prev_btn: gtk4::Button,
    pub next_btn: gtk4::Button,
    pub replace_btn: gtk4::Button,
    pub replace_all_btn: gtk4::Button,
    pub close_btn: gtk4::Button,
    pub visible_flag: Cell<bool>,
}

impl FindBar {
    pub fn new() -> Self {
        let find_entry = gtk4::Entry::builder()
            .placeholder_text("Find in note…")
            .hexpand(true)
            .width_chars(24)
            .build();

        let status_label = gtk4::Label::new(Some(""));
        status_label.add_css_class("progopad-find-status");
        status_label.set_width_chars(10);

        let prev_btn = gtk4::Button::builder()
            .icon_name("go-up-symbolic")
            .tooltip_text("Previous match (Shift+F3)")
            .focus_on_click(false)
            .build();
        prev_btn.add_css_class("flat");

        let next_btn = gtk4::Button::builder()
            .icon_name("go-down-symbolic")
            .tooltip_text("Next match (F3)")
            .focus_on_click(false)
            .build();
        next_btn.add_css_class("flat");

        let case_btn = gtk4::ToggleButton::builder()
            .label("Aa")
            .tooltip_text("Match case")
            .focus_on_click(false)
            .build();
        case_btn.add_css_class("flat");
        case_btn.add_css_class("progopad-find-opt");

        let word_btn = gtk4::ToggleButton::builder()
            .label("W")
            .tooltip_text("Whole word")
            .focus_on_click(false)
            .build();
        word_btn.add_css_class("flat");
        word_btn.add_css_class("progopad-find-opt");

        let regex_btn = gtk4::ToggleButton::builder()
            .label(".*")
            .tooltip_text("Regular expression (PCRE2)")
            .focus_on_click(false)
            .build();
        regex_btn.add_css_class("flat");
        regex_btn.add_css_class("progopad-find-opt");

        let replace_toggle = gtk4::ToggleButton::builder()
            .label("Replace")
            .tooltip_text("Show replace (Ctrl+H)")
            .focus_on_click(false)
            .build();
        replace_toggle.add_css_class("flat");

        let close_btn = gtk4::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Close (Esc)")
            .focus_on_click(false)
            .build();
        close_btn.add_css_class("flat");

        let find_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
        find_row.append(&find_entry);
        find_row.append(&status_label);
        find_row.append(&prev_btn);
        find_row.append(&next_btn);
        find_row.append(&case_btn);
        find_row.append(&word_btn);
        find_row.append(&regex_btn);
        find_row.append(&replace_toggle);
        find_row.append(&close_btn);

        let replace_entry = gtk4::Entry::builder()
            .placeholder_text("Replace with…")
            .hexpand(true)
            .width_chars(24)
            .build();

        let replace_btn = gtk4::Button::builder()
            .label("Replace")
            .focus_on_click(false)
            .build();
        let replace_all_btn = gtk4::Button::builder()
            .label("Replace All")
            .focus_on_click(false)
            .build();

        let replace_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        replace_row.append(&replace_entry);
        replace_row.append(&replace_btn);
        replace_row.append(&replace_all_btn);
        replace_row.set_visible(false);

        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 5);
        outer.add_css_class("progopad-find-bar");
        outer.append(&find_row);
        outer.append(&replace_row);

        let container = gtk4::Revealer::builder()
            .reveal_child(false)
            .transition_type(gtk4::RevealerTransitionType::SlideDown)
            .transition_duration(120)
            .child(&outer)
            .build();

        Self {
            container,
            find_entry,
            replace_row,
            replace_entry,
            status_label,
            case_btn,
            word_btn,
            regex_btn,
            replace_toggle,
            prev_btn,
            next_btn,
            replace_btn,
            replace_all_btn,
            close_btn,
            visible_flag: Cell::new(false),
        }
    }

    pub fn options(&self) -> SearchOptions {
        SearchOptions {
            case_sensitive: self.case_btn.is_active(),
            whole_word: self.word_btn.is_active(),
            use_regex: self.regex_btn.is_active(),
        }
    }

    pub fn show(&self, with_replace: bool) {
        self.visible_flag.set(true);
        self.container.set_reveal_child(true);
        self.replace_toggle.set_active(with_replace);
        self.replace_row.set_visible(with_replace);
        self.find_entry.grab_focus();
        self.find_entry.select_region(0, -1);
    }

    pub fn hide(&self) {
        self.visible_flag.set(false);
        self.container.set_reveal_child(false);
    }
}

pub fn wire_find_bar(state: &Rc<WindowState>) {
    let fb = &state.find_bar;

    // Escape closes find bar from either entry.
    for entry in [&fb.find_entry, &fb.replace_entry] {
        let key = gtk4::EventControllerKey::new();
        let s = Rc::downgrade(state);
        key.connect_key_pressed(move |_, keyval, _, _| {
            if keyval == gdk::Key::Escape
                && let Some(state) = s.upgrade()
            {
                state.find_bar.hide();
                if let Some(tab) = state.active_tab() {
                    tab.view.grab_focus();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        entry.add_controller(key);
    }

    let s = Rc::downgrade(state);
    fb.close_btn.connect_clicked(move |_| {
        if let Some(state) = s.upgrade() {
            state.find_bar.hide();
            if let Some(tab) = state.active_tab() {
                tab.view.grab_focus();
            }
        }
    });

    let s = Rc::downgrade(state);
    fb.replace_toggle.connect_toggled(move |btn| {
        if let Some(state) = s.upgrade() {
            state.find_bar.replace_row.set_visible(btn.is_active());
        }
    });

    let s = Rc::downgrade(state);
    fb.find_entry.connect_changed(move |_| {
        if let Some(state) = s.upgrade() {
            refresh_match_count(&state);
        }
    });

    let s = Rc::downgrade(state);
    fb.find_entry.connect_activate(move |_| {
        if let Some(state) = s.upgrade() {
            jump_match(&state, true);
        }
    });

    for toggle in [&fb.case_btn, &fb.word_btn, &fb.regex_btn] {
        let s = Rc::downgrade(state);
        toggle.connect_toggled(move |_| {
            if let Some(state) = s.upgrade() {
                refresh_match_count(&state);
            }
        });
    }

    let s = Rc::downgrade(state);
    fb.next_btn.connect_clicked(move |_| {
        if let Some(state) = s.upgrade() {
            jump_match(&state, true);
        }
    });

    let s = Rc::downgrade(state);
    fb.prev_btn.connect_clicked(move |_| {
        if let Some(state) = s.upgrade() {
            jump_match(&state, false);
        }
    });

    let s = Rc::downgrade(state);
    fb.replace_btn.connect_clicked(move |_| {
        if let Some(state) = s.upgrade() {
            replace_current_match(&state);
        }
    });

    let s = Rc::downgrade(state);
    fb.replace_all_btn.connect_clicked(move |_| {
        if let Some(state) = s.upgrade() {
            replace_all_in_active(&state);
        }
    });
}

pub fn refresh_match_count(state: &Rc<WindowState>) {
    let query = state.find_bar.find_entry.text().to_string();
    if query.is_empty() {
        state.find_bar.status_label.set_text("");
        return;
    }
    let Some(tab) = state.active_tab() else {
        return;
    };
    let text = tab.full_text();
    let matches = match find_all_matches(&text, &query, state.find_bar.options()) {
        Ok(m) => m,
        Err(msg) => {
            state.find_bar.status_label.set_text(&msg);
            return;
        }
    };
    if matches.is_empty() {
        state.find_bar.status_label.set_text("No matches");
    } else {
        let cursor = tab.buffer.iter_at_mark(&tab.buffer.get_insert()).offset() as usize;
        let idx = matches
            .iter()
            .position(|&(s, e)| cursor >= s && cursor <= e)
            .map(|i| i + 1)
            .unwrap_or(0);
        if idx > 0 {
            state
                .find_bar
                .status_label
                .set_text(&format!("{idx} of {}", matches.len()));
        } else {
            state
                .find_bar
                .status_label
                .set_text(&format!("{} matches", matches.len()));
        }
    }
}

pub fn jump_match(state: &Rc<WindowState>, forward: bool) {
    let query = state.find_bar.find_entry.text().to_string();
    if query.is_empty() {
        if !state.find_bar.visible_flag.get() {
            state.find_bar.show(false);
        }
        return;
    }
    let Some(tab) = state.active_tab() else {
        return;
    };
    let text = tab.full_text();
    let from = if let Some((s, e)) = tab.buffer.selection_bounds() {
        if forward {
            e.offset() as usize
        } else {
            s.offset() as usize
        }
    } else {
        tab.buffer.iter_at_mark(&tab.buffer.get_insert()).offset() as usize
    };
    let opts = state.find_bar.options();
    match find_next_match(&text, &query, from, opts, forward) {
        Ok(Some((start_off, end_off))) => {
            let start = tab.buffer.iter_at_offset(start_off as i32);
            let end = tab.buffer.iter_at_offset(end_off as i32);
            tab.buffer.select_range(&start, &end);
            let mut mark_iter = start;
            tab.view.scroll_to_iter(&mut mark_iter, 0.2, false, 0.0, 0.35);
            refresh_match_count(state);
        }
        Ok(None) => refresh_match_count(state),
        Err(msg) => state.find_bar.status_label.set_text(&msg),
    }
}

fn replace_current_match(state: &Rc<WindowState>) {
    let query = state.find_bar.find_entry.text().to_string();
    if query.is_empty() {
        return;
    }
    let replacement = state.find_bar.replace_entry.text().to_string();
    let Some(tab) = state.active_tab() else {
        return;
    };
    let opts = state.find_bar.options();
    if let Some((mut start, mut end)) = tab.buffer.selection_bounds() {
        let selected = tab.buffer.text(&start, &end, true);
        let matches = find_all_matches(&selected, &query, opts).unwrap_or_default();
        if matches.len() == 1 && matches[0] == (0, selected.chars().count()) {
            let start_off = start.offset();
            tab.buffer.begin_user_action();
            tab.buffer.delete(&mut start, &mut end);
            let mut ins = tab.buffer.iter_at_offset(start_off);
            tab.buffer.insert(&mut ins, &replacement);
            tab.buffer.end_user_action();
        }
    }
    jump_match(state, true);
}

fn replace_all_in_active(state: &Rc<WindowState>) {
    let query = state.find_bar.find_entry.text().to_string();
    if query.is_empty() {
        return;
    }
    let replacement = state.find_bar.replace_entry.text().to_string();
    let Some(tab) = state.active_tab() else {
        return;
    };
    let text = tab.full_text();
    match replace_all_matches(&text, &query, &replacement, state.find_bar.options()) {
        Ok((updated, count)) if count > 0 => {
            tab.buffer.begin_user_action();
            tab.buffer.set_text(&updated);
            tab.buffer.end_user_action();
            state
                .find_bar
                .status_label
                .set_text(&format!("Replaced {count}"));
        }
        Ok(_) => state.find_bar.status_label.set_text("No matches"),
        Err(msg) => state.find_bar.status_label.set_text(&msg),
    }
}

pub fn show_go_to_line_dialog(state: &Rc<WindowState>) {
    let Some(tab) = state.active_tab() else {
        return;
    };
    let total_lines = tab.buffer.line_count().max(1);
    let dialog = adw::AlertDialog::builder()
        .heading("Go to Line")
        .body(format!("Enter a line number (1 – {total_lines}):"))
        .build();
    let entry = gtk4::Entry::builder()
        .placeholder_text("Line number")
        .activates_default(true)
        .input_purpose(gtk4::InputPurpose::Digits)
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("go", "Go");
    dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("go"));
    dialog.set_close_response("cancel");

    let tab_weak = Rc::downgrade(&tab);
    dialog.connect_response(None, move |_, response| {
        if response == "go"
            && let Some(tab) = tab_weak.upgrade()
            && let Ok(line_num) = entry.text().trim().parse::<i32>()
        {
            let target_idx = (line_num - 1).clamp(0, total_lines - 1);
            if let Some(mut iter) = tab.buffer.iter_at_line(target_idx) {
                tab.buffer.place_cursor(&iter);
                tab.view.scroll_to_iter(&mut iter, 0.2, false, 0.0, 0.3);
                tab.view.grab_focus();
            }
        }
    });
    dialog.present(Some(&state.window));
}

pub fn show_search_all_notes_dialog(state: &Rc<WindowState>) {
    let dialog = adw::Dialog::builder()
        .title("Search All Notes")
        .content_width(600)
        .content_height(460)
        .can_close(true)
        .build();

    let header = adw::HeaderBar::new();

    let search_entry = gtk4::SearchEntry::builder()
        .placeholder_text("Search across all encrypted notes…")
        .hexpand(true)
        .build();
    let case_check = gtk4::CheckButton::with_label("Match case");

    let top = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    top.set_margin_top(10);
    top.set_margin_bottom(8);
    top.set_margin_start(14);
    top.set_margin_end(14);
    top.append(&search_entry);
    top.append(&case_check);

    let list_box = gtk4::ListBox::new();
    list_box.set_selection_mode(gtk4::SelectionMode::None);
    list_box.set_valign(gtk4::Align::Start);
    list_box.add_css_class("progopad-flat-list");

    let scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .margin_start(14)
        .margin_end(14)
        .margin_bottom(14)
        .child(&list_box)
        .build();

    let status = gtk4::Label::new(Some("Type to search your notes."));
    status.set_xalign(0.0);
    status.set_margin_start(16);
    status.set_margin_bottom(8);
    status.add_css_class("dim-label");

    let body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    body.append(&top);
    body.append(&status);
    body.append(&scroll);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&body));
    dialog.set_child(Some(&toolbar));

    let populate = {
        let s = Rc::downgrade(state);
        let list = list_box.clone();
        let entry = search_entry.clone();
        let case = case_check.clone();
        let status = status.clone();
        let dlg = dialog.clone();
        Rc::new(move || {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let query = entry.text().to_string();
            if query.trim().is_empty() {
                status.set_text("Type to search your notes.");
                return;
            }
            let Some(state) = s.upgrade() else {
                return;
            };
            state.autosave_all_now();
            let hits = {
                let borrow = state.store.borrow();
                let Some(store) = borrow.as_ref() else {
                    status.set_text("Vault is locked.");
                    return;
                };
                match store.search_all_notes(&query, case.is_active(), 100) {
                    Ok(h) => h,
                    Err(e) => {
                        status.set_text(&e);
                        return;
                    }
                }
            };
            if hits.is_empty() {
                status.set_text("No matches found.");
                return;
            }
            status.set_text(&format!("{} match(es)", hits.len()));
            for hit in hits {
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&format!(
                        "{}  ·  Ln {}",
                        hit.title, hit.line_number
                    )))
                    .subtitle(glib::markup_escape_text(&hit.line_preview))
                    .activatable(true)
                    .build();
                let s_click = s.clone();
                let dlg_click = dlg.clone();
                let note_id = hit.note_id;
                let char_off = hit.char_offset as i32;
                row.connect_activated(move |_| {
                    if let Some(state) = s_click.upgrade() {
                        open_note_by_id(&state, note_id, Some(char_off));
                    }
                    dlg_click.close();
                });
                list.append(&row);
            }
        })
    };

    let p1 = populate.clone();
    search_entry.connect_search_changed(move |_| p1());
    let p2 = populate.clone();
    case_check.connect_toggled(move |_| p2());

    dialog.set_focus(Some(&search_entry));
    dialog.present(Some(&state.window));
}
