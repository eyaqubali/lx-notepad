//! Quick Note Switcher (`Ctrl+K`) using native `adw::Dialog`
//! (single titlebar, close button, click-outside & Esc to dismiss, tight list layout).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4::glib;
use libadwaita as adw;

use crate::text_stats::title_from_content;
use crate::window::{WindowState, open_note_by_id};

pub fn show_quick_switcher(state: &Rc<WindowState>) {
    state.autosave_all_now();

    let dialog = adw::Dialog::builder()
        .title("Quick Switch Note")
        .content_width(520)
        .content_height(400)
        .can_close(true)
        .build();

    let header = adw::HeaderBar::new();

    let entry = gtk4::SearchEntry::builder()
        .placeholder_text("Jump to note by title, #tag, or text…")
        .hexpand(true)
        .margin_top(10)
        .margin_start(14)
        .margin_end(14)
        .margin_bottom(8)
        .build();

    let list = gtk4::ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::None);
    list.set_valign(gtk4::Align::Start);
    list.add_css_class("progopad-flat-list");

    let scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .margin_start(14)
        .margin_end(14)
        .margin_bottom(14)
        .child(&list)
        .build();

    let body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    body.append(&entry);
    body.append(&scroll);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&body));
    dialog.set_child(Some(&toolbar));

    let notes = state
        .store
        .borrow()
        .as_ref()
        .and_then(|s| s.list_all_notes().ok())
        .unwrap_or_default();
    let first_match_id: Rc<RefCell<Option<i64>>> = Rc::new(RefCell::new(None));

    let populate = {
        let list = list.clone();
        let notes = notes.clone();
        let first_id = first_match_id.clone();
        let s = Rc::downgrade(state);
        let dlg_ref = dialog.clone();
        move |raw_query: &str| {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let needle = raw_query.trim().trim_start_matches('#').to_lowercase();
            let mut first: Option<i64> = None;

            for note in &notes {
                let title = note
                    .custom_title
                    .clone()
                    .or_else(|| {
                        note.external_path.as_ref().map(|p| {
                            p.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("File")
                                .to_string()
                        })
                    })
                    .unwrap_or_else(|| title_from_content(&note.content));
                let matches = needle.is_empty()
                    || title.to_lowercase().contains(&needle)
                    || note.tags.to_lowercase().contains(&needle)
                    || note.content.to_lowercase().contains(&needle);
                if !matches {
                    continue;
                }
                if first.is_none() {
                    first = Some(note.id);
                }
                let mut meta_parts = Vec::new();
                if note.is_pinned {
                    meta_parts.push("Pinned".to_string());
                } else if note.is_open {
                    meta_parts.push("Open".to_string());
                }
                if note.is_readonly {
                    meta_parts.push("Read-only".to_string());
                }
                if !note.tags.trim().is_empty() {
                    meta_parts.push(format!("#{}", note.tags.replace(',', " #")));
                }
                let subtitle = if meta_parts.is_empty() {
                    note.content
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("")
                        .trim()
                        .chars()
                        .take(64)
                        .collect()
                } else {
                    meta_parts.join("  ·  ")
                };

                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&title))
                    .subtitle(glib::markup_escape_text(&subtitle))
                    .activatable(true)
                    .build();
                let s_open = s.clone();
                let d_open = dlg_ref.clone();
                let note_id = note.id;
                row.connect_activated(move |_| {
                    if let Some(state) = s_open.upgrade() {
                        open_note_by_id(&state, note_id, None);
                    }
                    d_open.close();
                });
                list.append(&row);
            }
            if first.is_none() {
                list.append(&adw::ActionRow::builder().title("No matching notes.").build());
            }
            *first_id.borrow_mut() = first;
        }
    };

    populate("");
    entry.connect_search_changed(move |e| populate(&e.text()));

    let s_ent = Rc::downgrade(state);
    let dlg_ent = dialog.clone();
    let first_ent = first_match_id;
    entry.connect_activate(move |_| {
        if let (Some(id), Some(state)) = (*first_ent.borrow(), s_ent.upgrade()) {
            open_note_by_id(&state, id, None);
        }
        dlg_ent.close();
    });

    dialog.set_focus(Some(&entry));
    dialog.present(Some(&state.window));
}
