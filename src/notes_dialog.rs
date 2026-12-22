//! Notes list & Trash dialog using native `adw::Dialog`
//! (single titlebar, close button, click-outside & Esc to dismiss, tight list layout).
//! Closing a tab keeps the note; only permanent delete asks to confirm.

use std::rc::Rc;

use adw::prelude::*;
use gtk4::glib;
use libadwaita as adw;

use crate::text_stats::title_from_content;
use crate::window::{WindowState, open_note_by_id};

fn format_timestamp(unix_secs: i64) -> String {
    glib::DateTime::from_unix_local(unix_secs)
        .ok()
        .and_then(|dt| dt.format("%Y-%m-%d %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "—".to_string())
}

pub fn show_notes_list_dialog(state: &Rc<WindowState>) {
    state.autosave_all_now();

    let dialog = adw::Dialog::builder()
        .title("All Notes & Trash")
        .content_width(680)
        .content_height(520)
        .can_close(true)
        .build();

    let stack = adw::ViewStack::new();
    let switcher_top = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();

    let header = adw::HeaderBar::builder()
        .title_widget(&switcher_top)
        .build();

    let filter_entry = gtk4::SearchEntry::builder()
        .placeholder_text("Filter by title, #tag, or snippet…")
        .margin_start(14)
        .margin_end(14)
        .margin_top(10)
        .margin_bottom(8)
        .build();

    let notes_list = gtk4::ListBox::new();
    notes_list.set_selection_mode(gtk4::SelectionMode::None);
    notes_list.set_valign(gtk4::Align::Start);
    notes_list.add_css_class("progopad-flat-list");
    let notes_scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .margin_top(2)
        .margin_bottom(14)
        .margin_start(14)
        .margin_end(14)
        .child(&notes_list)
        .build();

    let notes_page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    notes_page.append(&filter_entry);
    notes_page.append(&notes_scroll);

    let trash_list = gtk4::ListBox::new();
    trash_list.set_selection_mode(gtk4::SelectionMode::None);
    trash_list.set_valign(gtk4::Align::Start);
    trash_list.add_css_class("progopad-flat-list");
    let trash_scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .margin_top(14)
        .margin_bottom(14)
        .margin_start(14)
        .margin_end(14)
        .child(&trash_list)
        .build();

    stack.add_titled_with_icon(&notes_page, Some("notes"), "Notes", "document-edit-symbolic");
    stack.add_titled_with_icon(&trash_scroll, Some("trash"), "Trash", "user-trash-symbolic");

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));
    dialog.set_child(Some(&toolbar));

    populate_lists(state, &notes_list, &trash_list, &dialog, "");

    let s_f = Rc::downgrade(state);
    let nl_f = notes_list.clone();
    let tl_f = trash_list.clone();
    let dlg_f = dialog.clone();
    filter_entry.connect_search_changed(move |entry| {
        if let Some(state) = s_f.upgrade() {
            populate_lists(&state, &nl_f, &tl_f, &dlg_f, &entry.text());
        }
    });

    dialog.set_focus(Some(&filter_entry));
    dialog.present(Some(&state.window));
}

fn populate_lists(
    state: &Rc<WindowState>,
    notes_list: &gtk4::ListBox,
    trash_list: &gtk4::ListBox,
    dialog: &adw::Dialog,
    filter: &str,
) {
    while let Some(c) = notes_list.first_child() {
        notes_list.remove(&c);
    }
    while let Some(c) = trash_list.first_child() {
        trash_list.remove(&c);
    }

    let (all_notes, trashed_notes) = {
        let borrow = state.store.borrow();
        let Some(store) = borrow.as_ref() else {
            return;
        };
        (
            store.list_all_notes().unwrap_or_default(),
            store.list_trash_notes().unwrap_or_default(),
        )
    };

    let needle = filter.trim().trim_start_matches('#').to_lowercase();
    let mut shown = 0usize;

    for note in all_notes {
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

        if !needle.is_empty()
            && !title.to_lowercase().contains(&needle)
            && !note.tags.to_lowercase().contains(&needle)
            && !note.content.to_lowercase().contains(&needle)
        {
            continue;
        }
        shown += 1;

        let mut badges = Vec::new();
        if note.is_pinned {
            badges.push("Pinned");
        }
        if note.is_readonly {
            badges.push("Read-only");
        }
        if note.external_path.is_some() {
            badges.push("Disk file");
        } else if note.is_open {
            badges.push("Open");
        }
        let tags_display = if note.tags.trim().is_empty() {
            String::new()
        } else {
            let formatted: Vec<String> = note
                .tags
                .split(',')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(|t| format!("#{t}"))
                .collect();
            if formatted.is_empty() {
                String::new()
            } else {
                format!("{}  ·  ", formatted.join(" "))
            }
        };
        let meta = format!(
            "{tags_display}Created {}  ·  Modified {}",
            format_timestamp(note.created_at),
            format_timestamp(note.updated_at)
        );
        let subtitle = if badges.is_empty() {
            meta
        } else {
            format!("[{}]  {meta}", badges.join(", "))
        };

        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&title))
            .subtitle(glib::markup_escape_text(&subtitle))
            .activatable(true)
            .build();

        let tag_btn = gtk4::Button::builder()
            .icon_name("tag-symbolic")
            .tooltip_text("Edit tags")
            .valign(gtk4::Align::Center)
            .build();
        tag_btn.add_css_class("flat");
        let s_tag = Rc::downgrade(state);
        let nl_t = notes_list.clone();
        let tl_t = trash_list.clone();
        let dlg_t = dialog.clone();
        let note_id = note.id;
        let current_tags = note.tags.clone();
        let filter_copy = filter.to_string();
        tag_btn.connect_clicked(move |_| {
            let td = adw::AlertDialog::builder()
                .heading("Edit Tags")
                .body("Comma-separated tags (e.g. work, ideas, personal).")
                .build();
            let entry = gtk4::Entry::builder()
                .text(&current_tags)
                .activates_default(true)
                .build();
            td.set_extra_child(Some(&entry));
            td.add_response("cancel", "Cancel");
            td.add_response("save", "Save");
            td.set_response_appearance("save", adw::ResponseAppearance::Suggested);
            td.set_default_response(Some("save"));
            td.set_close_response("cancel");

            let s_d = s_tag.clone();
            let nl2 = nl_t.clone();
            let tl2 = tl_t.clone();
            let dlg2 = dlg_t.clone();
            let f2 = filter_copy.clone();
            td.connect_response(None, move |_, resp| {
                if resp == "save"
                    && let Some(state) = s_d.upgrade()
                {
                    let new_tags = entry.text().trim().to_string();
                    if let Some(store) = state.store.borrow().as_ref() {
                        let _ = store.update_note_tags(note_id, &new_tags);
                    }
                    if let Some(open_tab) = state
                        .tabs
                        .borrow()
                        .iter()
                        .find(|t| t.note_id.get() == Some(note_id))
                    {
                        *open_tab.tags.borrow_mut() = new_tags;
                    }
                    populate_lists(&state, &nl2, &tl2, &dlg2, &f2);
                }
            });
            td.present(Some(&dlg_t));
        });
        row.add_suffix(&tag_btn);

        let trash_btn = gtk4::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Move to Trash")
            .valign(gtk4::Align::Center)
            .build();
        trash_btn.add_css_class("flat");
        let s_tr = Rc::downgrade(state);
        let nl = notes_list.clone();
        let tl = trash_list.clone();
        let dlg = dialog.clone();
        let f_tr = filter.to_string();
        trash_btn.connect_clicked(move |_| {
            if let Some(state) = s_tr.upgrade() {
                state.move_note_to_trash(note_id);
                populate_lists(&state, &nl, &tl, &dlg, &f_tr);
            }
        });
        row.add_suffix(&trash_btn);

        let s_open = Rc::downgrade(state);
        let dlg_open = dialog.clone();
        row.connect_activated(move |_| {
            if let Some(state) = s_open.upgrade() {
                open_note_by_id(&state, note_id, None);
            }
            dlg_open.close();
        });
        notes_list.append(&row);
    }

    if shown == 0 {
        notes_list.append(&adw::ActionRow::builder().title("No matching notes.").build());
    }

    if trashed_notes.is_empty() {
        trash_list.append(&adw::ActionRow::builder().title("Trash is empty.").build());
    }
    for note in trashed_notes {
        let title = note
            .custom_title
            .clone()
            .unwrap_or_else(|| title_from_content(&note.content));
        let snippet: String = note.content.chars().take(72).collect();
        let subtitle = format!(
            "{}  ·  Modified {}",
            snippet.replace('\n', " "),
            format_timestamp(note.updated_at)
        );

        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&title))
            .subtitle(glib::markup_escape_text(&subtitle))
            .build();

        let restore_btn = gtk4::Button::builder()
            .label("Restore")
            .valign(gtk4::Align::Center)
            .build();
        restore_btn.add_css_class("flat");
        let s_res = Rc::downgrade(state);
        let nl = notes_list.clone();
        let tl = trash_list.clone();
        let dlg = dialog.clone();
        let note_id = note.id;
        let f_res = filter.to_string();
        restore_btn.connect_clicked(move |_| {
            if let Some(state) = s_res.upgrade() {
                if let Some(store) = state.store.borrow().as_ref() {
                    let _ = store.restore_from_trash(note_id);
                }
                populate_lists(&state, &nl, &tl, &dlg, &f_res);
            }
        });
        row.add_suffix(&restore_btn);

        let del_btn = gtk4::Button::builder()
            .icon_name("edit-delete-symbolic")
            .tooltip_text("Delete permanently…")
            .valign(gtk4::Align::Center)
            .build();
        del_btn.add_css_class("flat");
        del_btn.add_css_class("destructive-action");
        let s_del = Rc::downgrade(state);
        let nl2 = notes_list.clone();
        let tl2 = trash_list.clone();
        let dlg2 = dialog.clone();
        let title_clone = title.clone();
        let f_del = filter.to_string();
        del_btn.connect_clicked(move |_| {
            let confirm = adw::AlertDialog::builder()
                .heading("Delete Note Permanently?")
                .body(format!(
                    "“{title_clone}” will be permanently erased from the encrypted database. This cannot be undone."
                ))
                .build();
            confirm.add_response("cancel", "Cancel");
            confirm.add_response("delete", "Delete Permanently");
            confirm.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
            confirm.set_default_response(Some("cancel"));
            confirm.set_close_response("cancel");

            let s_d = s_del.clone();
            let nl3 = nl2.clone();
            let tl3 = tl2.clone();
            let dlg3 = dlg2.clone();
            let f3 = f_del.clone();
            confirm.connect_response(None, move |_, resp| {
                if resp == "delete"
                    && let Some(state) = s_d.upgrade()
                {
                    if let Some(store) = state.store.borrow().as_ref() {
                        let _ = store.delete_permanently(note_id);
                    }
                    populate_lists(&state, &nl3, &tl3, &dlg3, &f3);
                }
            });
            confirm.present(Some(&dlg2));
        });
        row.add_suffix(&del_btn);

        trash_list.append(&row);
    }
}
