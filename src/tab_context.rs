//! Tab right-click context popover and tab management dialogs (Rename, Close Others, Close All).

use std::rc::Rc;

use adw::prelude::*;
use gtk4::{gdk, glib};
use libadwaita as adw;

use crate::file_actions::{copy_tab_into_notes, prompt_save_tab_as};
use crate::tab::NoteTab;
use crate::window::{WindowState, create_tab, duplicate_tab};

pub fn show_tab_context_popover(
    state: &Rc<WindowState>,
    tab_id: u64,
    anchor: &gtk4::Box,
    x: f64,
    y: f64,
) {
    let popover = gtk4::Popover::builder()
        .has_arrow(false)
        .autohide(true)
        .pointing_to(&gdk::Rectangle::new(x as i32, y as i32, 1, 1))
        .build();
    popover.add_css_class("progopad-ctx-popover");

    let list = gtk4::Box::new(gtk4::Orientation::Vertical, 1);
    list.add_css_class("progopad-ctx-menu");

    let has_multiple = state.tabs.borrow().len() > 1;
    let tab_opt = state.tab_by_id(tab_id);
    let has_custom_title = tab_opt.as_ref().is_some_and(|t| t.custom_title.borrow().is_some());
    let is_pinned = tab_opt.as_ref().is_some_and(|t| t.is_pinned.get());
    let is_readonly = tab_opt.as_ref().is_some_and(|t| t.is_readonly.get());
    let has_unpinned_others = state
        .tabs
        .borrow()
        .iter()
        .any(|t| t.id != tab_id && !t.is_pinned.get());
    let has_any_unpinned = state.tabs.borrow().iter().any(|t| !t.is_pinned.get());

    // Rename Tab…
    let rename_btn = ctx_menu_button("Rename Tab…", None);
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    rename_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade() {
            let target = state.tab_by_id(tab_id);
            show_rename_dialog(&state, target);
        }
    });
    list.append(&rename_btn);

    // Reset Title to First Line
    let reset_btn = ctx_menu_button("Reset Title to First Line", None);
    reset_btn.set_sensitive(has_custom_title);
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    reset_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade()
            && let Some(tab) = state.tab_by_id(tab_id)
        {
            tab.set_custom_title(None);
        }
    });
    list.append(&reset_btn);

    // Pin / Unpin Tab
    let pin_btn = ctx_menu_button(if is_pinned { "Unpin Tab" } else { "Pin Tab" }, None);
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    pin_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade() {
            state.toggle_pin_tab(tab_id);
        }
    });
    list.append(&pin_btn);

    // Read-Only Toggle
    let ro_btn = ctx_menu_button(
        if is_readonly {
            "Allow Editing (Unlock Read-Only)"
        } else {
            "Make Read-Only"
        },
        None,
    );
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    ro_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade()
            && let Some(tab) = state.tab_by_id(tab_id)
        {
            let next = !tab.is_readonly.get();
            tab.set_readonly(next);
            state.update_status_file_info(&tab);
            state.sync_undo_redo_actions();
            state.schedule_autosave();
        }
    });
    list.append(&ro_btn);

    // Edit Tags…
    let tags_btn = ctx_menu_button("Edit Tags…", None);
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    tags_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade() {
            show_edit_tags_dialog(&state, tab_id);
        }
    });
    list.append(&tags_btn);

    let sep_save = gtk4::Separator::new(gtk4::Orientation::Horizontal);
    sep_save.add_css_class("progopad-ctx-sep");
    list.append(&sep_save);

    // Save As…
    let save_as_btn = ctx_menu_button("Save As…", Some("Ctrl+Shift+S"));
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    save_as_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade() {
            prompt_save_tab_as(&state, tab_id);
        }
    });
    list.append(&save_as_btn);

    // Copy into Notes (only when tab is an unencrypted disk file)
    let is_disk_file = state
        .tab_by_id(tab_id)
        .is_some_and(|t| t.external_file.borrow().is_some());
    if is_disk_file {
        let copy_btn = ctx_menu_button("Copy into Notes (Encrypted)", None);
        let s = Rc::downgrade(state);
        let pop = popover.clone();
        copy_btn.connect_clicked(move |_| {
            pop.popdown();
            if let Some(state) = s.upgrade() {
                copy_tab_into_notes(&state, tab_id);
            }
        });
        list.append(&copy_btn);
    }

    // Move to Trash (no confirmation needed per spec; only permanent delete confirms)
    let trash_btn = ctx_menu_button("Move Note to Trash", None);
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    trash_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade()
            && let Some(tab) = state.tab_by_id(tab_id)
            && let Some(note_id) = tab.note_id.get()
        {
            state.move_note_to_trash(note_id);
        }
    });
    list.append(&trash_btn);

    let sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);
    sep.add_css_class("progopad-ctx-sep");
    list.append(&sep);

    // New Tab
    let new_btn = ctx_menu_button("New Tab", Some("Ctrl+N"));
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    new_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade() {
            let tab = create_tab(&state);
            tab.view.grab_focus();
        }
    });
    list.append(&new_btn);

    // Duplicate Tab
    let dup_btn = ctx_menu_button("Duplicate Tab", None);
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    dup_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade() {
            duplicate_tab(&state, tab_id);
        }
    });
    list.append(&dup_btn);

    // Close Tab
    let close_btn = ctx_menu_button("Close Tab", Some("Ctrl+W"));
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    close_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade()
            && let Some(tab) = state.tab_by_id(tab_id)
        {
            state.tab_view.close_page(&tab.page);
        }
    });
    list.append(&close_btn);

    // Close Other Tabs… (disabled when only 1 tab or all others are pinned)
    let close_other_btn = ctx_menu_button("Close Other Tabs…", None);
    close_other_btn.set_sensitive(has_multiple && has_unpinned_others);
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    close_other_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade() {
            show_close_other_tabs_dialog(&state, tab_id);
        }
    });
    list.append(&close_other_btn);

    // Close All Tabs… (disabled when only 1 tab is open; skips pinned tabs)
    let close_all_btn = ctx_menu_button("Close All Tabs…", None);
    close_all_btn.set_sensitive(has_multiple && has_any_unpinned);
    let s = Rc::downgrade(state);
    let pop = popover.clone();
    close_all_btn.connect_clicked(move |_| {
        pop.popdown();
        if let Some(state) = s.upgrade() {
            show_close_all_tabs_dialog(&state);
        }
    });
    list.append(&close_all_btn);

    popover.set_child(Some(&list));
    popover.set_parent(anchor);
    popover.connect_closed(|p| {
        let p_weak = p.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(p) = p_weak.upgrade()
                && p.parent().is_some()
            {
                p.unparent();
            }
        });
    });
    popover.popup();
}

pub fn show_rename_dialog(state: &Rc<WindowState>, target: Option<Rc<NoteTab>>) {
    let Some(tab) = target.or_else(|| state.active_tab()) else {
        return;
    };
    let dialog = adw::AlertDialog::builder()
        .heading("Rename Tab")
        .body("Leave blank to use the first line of the note.")
        .build();

    let entry = gtk4::Entry::builder()
        .text(tab.current_title())
        .activates_default(true)
        .placeholder_text("Untitled")
        .build();
    entry.select_region(0, -1);
    dialog.set_extra_child(Some(&entry));

    dialog.add_response("cancel", "Cancel");
    dialog.add_response("rename", "Rename");
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");

    let tab_weak = Rc::downgrade(&tab);
    dialog.connect_response(None, move |_, response| {
        if response == "rename"
            && let Some(tab) = tab_weak.upgrade()
        {
            let text = entry.text().to_string();
            tab.set_custom_title(Some(text));
        }
    });

    dialog.present(Some(&state.window));
}

pub fn show_edit_tags_dialog(state: &Rc<WindowState>, tab_id: u64) {
    let Some(tab) = state.tab_by_id(tab_id) else {
        return;
    };
    let current = tab.tags.borrow().clone();
    let dialog = adw::AlertDialog::builder()
        .heading("Edit Note Tags")
        .body("Separate tags with commas (e.g. work, ideas, personal).")
        .build();
    let entry = gtk4::Entry::builder()
        .text(current)
        .placeholder_text("work, personal, todo")
        .activates_default(true)
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Save Tags");
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    dialog.connect_response(None, move |_, resp| {
        if resp == "save"
            && let Some(state) = s.upgrade()
            && let Some(tab) = state.tab_by_id(tab_id)
        {
            *tab.tags.borrow_mut() = entry.text().trim().to_string();
            tab.needs_db_save.set(true);
            state.schedule_autosave();
        }
    });
    dialog.present(Some(&state.window));
}

pub fn show_close_other_tabs_dialog(state: &Rc<WindowState>, keep_id: u64) {
    let to_close: Vec<u64> = state
        .tabs
        .borrow()
        .iter()
        .filter(|t| t.id != keep_id && !t.is_pinned.get())
        .map(|t| t.id)
        .collect();
    if to_close.is_empty() {
        return;
    }
    let keep_title = state
        .tab_by_id(keep_id)
        .map(|t| t.current_title())
        .unwrap_or_else(|| "this tab".to_string());
    let count = to_close.len();
    let body = if count == 1 {
        format!("Close 1 other unpinned tab and keep “{keep_title}” open?")
    } else {
        format!("Close {count} other unpinned tabs and keep “{keep_title}” open?")
    };

    let dialog = adw::AlertDialog::builder()
        .heading("Close Other Tabs?")
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("close", "Close Others");
    dialog.set_response_appearance("close", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    dialog.connect_response(None, move |_, response| {
        if response == "close"
            && let Some(state) = s.upgrade()
        {
            close_tabs_by_ids(&state, &to_close);
            if let Some(keep) = state.tab_by_id(keep_id) {
                state.tab_view.set_selected_page(&keep.page);
                keep.view.grab_focus();
            }
        }
    });
    dialog.present(Some(&state.window));
}

pub fn show_close_all_tabs_dialog(state: &Rc<WindowState>) {
    let total = state.tabs.borrow().len();
    if total <= 1 {
        return;
    }
    let to_close: Vec<u64> = state
        .tabs
        .borrow()
        .iter()
        .filter(|t| !t.is_pinned.get())
        .map(|t| t.id)
        .collect();
    if to_close.is_empty() {
        return;
    }
    let count = to_close.len();
    let pinned_kept = total - count;
    let body = if pinned_kept > 0 {
        format!("Close {count} unpinned tab(s)? {pinned_kept} pinned tab(s) will stay open.")
    } else {
        format!("Close all {count} tabs? A new blank tab will remain open.")
    };

    let dialog = adw::AlertDialog::builder()
        .heading("Close All Tabs?")
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("close-all", "Close All");
    dialog.set_response_appearance("close-all", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    dialog.connect_response(None, move |_, response| {
        if response == "close-all"
            && let Some(state) = s.upgrade()
        {
            close_tabs_by_ids(&state, &to_close);
        }
    });
    dialog.present(Some(&state.window));
}

pub fn can_bulk_close_tabs(tab_count: usize) -> bool {
    tab_count > 1
}

#[cfg(test)]
pub fn tab_ids_to_close_others(all_ids: &[u64], keep_id: u64) -> Vec<u64> {
    all_ids.iter().copied().filter(|&id| id != keep_id).collect()
}

fn close_tabs_by_ids(state: &Rc<WindowState>, ids: &[u64]) {
    let pages: Vec<adw::TabPage> = state
        .tabs
        .borrow()
        .iter()
        .filter(|t| ids.contains(&t.id))
        .map(|t| t.page.clone())
        .collect();
    for page in pages {
        state.tab_view.close_page(&page);
    }
}

fn ctx_menu_button(label: &str, accel: Option<&str>) -> gtk4::Button {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
    let title = gtk4::Label::new(Some(label));
    title.set_xalign(0.0);
    title.set_hexpand(true);
    row.append(&title);
    if let Some(shortcut) = accel {
        let accel_label = gtk4::Label::new(Some(shortcut));
        accel_label.add_css_class("progopad-ctx-accel");
        accel_label.set_xalign(1.0);
        row.append(&accel_label);
    }
    let btn = gtk4::Button::builder()
        .child(&row)
        .focus_on_click(false)
        .build();
    btn.add_css_class("flat");
    btn.add_css_class("progopad-ctx-item");
    btn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_others_filters_kept_tab() {
        assert_eq!(tab_ids_to_close_others(&[1, 2, 3, 4], 2), vec![1, 3, 4]);
        assert!(tab_ids_to_close_others(&[7], 7).is_empty());
    }

    #[test]
    fn bulk_close_requires_multiple_tabs() {
        assert!(!can_bulk_close_tabs(0));
        assert!(!can_bulk_close_tabs(1));
        assert!(can_bulk_close_tabs(2));
        assert!(can_bulk_close_tabs(5));
    }
}
