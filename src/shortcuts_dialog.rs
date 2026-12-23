//! Searchable Keyboard Shortcuts dialog (`F1`) using native `adw::Dialog`
//! (single titlebar, close button, click-outside & Esc to dismiss).

use adw::prelude::*;
use libadwaita as adw;

const SHORTCUT_GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "Tabs & Files",
        &[
            ("New tab", "Ctrl + N"),
            ("Open file (58+ plain-text formats)", "Ctrl + O"),
            ("Save opened disk file", "Ctrl + S"),
            ("Save As (export unencrypted)", "Ctrl + Shift + S"),
            ("Close tab (keeps note)", "Ctrl + W"),
            ("Reopen last closed tab", "Ctrl + Shift + T"),
            ("Next / previous tab", "Ctrl + Tab / Shift+Tab · Ctrl + Alt + → / ←"),
            ("Quick note switcher", "Ctrl + K"),
            ("All notes & Trash", "Ctrl + Shift + O"),
            ("Print", "Ctrl + P"),
            ("Quit", "Ctrl + Q"),
        ],
    ),
    (
        "Editing & Smart Lists",
        &[
            ("Undo / Redo", "Ctrl + Z / Ctrl + Y or Ctrl + Shift + Z"),
            ("Cut / Copy / Paste / Select All", "Ctrl + X / C / V / A"),
            ("Heading 1 / 2 / 3 / Normal", "Ctrl + Alt + 1 / 2 / 3 / 0"),
            ("Bold / Italic", "Ctrl + B / Ctrl + I"),
            ("Insert link / Clear formatting", "Ctrl + Shift + L / Ctrl + Shift + \\"),
            ("Bullet list (• )", "Ctrl + Alt + B"),
            ("Numbered list (1. )", "Ctrl + Alt + N"),
            ("Checklist (- [ ] )", "Ctrl + Alt + C"),
            ("Toggle checklist done", "Ctrl + Enter"),
            ("Indent / outdent lines", "Tab / Shift + Tab"),
            ("Duplicate line or selection", "Ctrl + D"),
            ("Move line up / down", "Alt + Up / Alt + Down"),
            ("Insert date and time", "F5"),
            ("Open selected link in browser", "Ctrl + Shift + U"),
        ],
    ),
    (
        "Search & Navigation",
        &[
            ("Find in note", "Ctrl + F"),
            ("Find and replace", "Ctrl + H"),
            ("Next / previous match", "F3 / Shift + F3"),
            ("Search across all notes", "Ctrl + Shift + F"),
            ("Go to line", "Ctrl + G"),
        ],
    ),
    (
        "View, Focus & Security",
        &[
            ("Zoom in / out / reset", "Ctrl + Plus / Minus / 0"),
            ("Focus / Zen mode", "Ctrl + Shift + J"),
            ("Full screen", "F11"),
            ("Settings", "Ctrl + ,"),
            ("Lock vault", "Ctrl + L"),
            ("Keyboard shortcuts", "F1"),
        ],
    ),
];

pub fn show_shortcuts_dialog(parent: &adw::ApplicationWindow) {
    let dialog = adw::Dialog::builder()
        .title("Keyboard Shortcuts")
        .content_width(620)
        .content_height(460)
        .can_close(true)
        .build();

    let header = adw::HeaderBar::new();

    let search = gtk4::SearchEntry::builder()
        .placeholder_text("Filter shortcuts…")
        .margin_start(14)
        .margin_end(14)
        .margin_top(10)
        .margin_bottom(8)
        .build();

    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
    content.set_valign(gtk4::Align::Start);
    content.set_margin_start(14);
    content.set_margin_end(14);
    content.set_margin_bottom(14);
    content.set_margin_top(4);

    let scroll = gtk4::ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .child(&content)
        .build();

    let body = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    body.append(&search);
    body.append(&scroll);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&body));
    dialog.set_child(Some(&toolbar));

    let populate = {
        let box_ref = content.clone();
        move |filter: &str| {
            while let Some(c) = box_ref.first_child() {
                box_ref.remove(&c);
            }
            let needle = filter.trim().to_lowercase();
            for (group_title, items) in SHORTCUT_GROUPS {
                let matching: Vec<_> = items
                    .iter()
                    .filter(|(label, keys)| {
                        needle.is_empty()
                            || label.to_lowercase().contains(&needle)
                            || keys.to_lowercase().contains(&needle)
                            || group_title.to_lowercase().contains(&needle)
                    })
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                let group_header = gtk4::Label::new(Some(group_title));
                group_header.set_xalign(0.0);
                group_header.add_css_class("heading");
                group_header.set_margin_top(6);
                group_header.set_margin_bottom(2);
                group_header.set_margin_start(6);
                box_ref.append(&group_header);

                let list = gtk4::ListBox::new();
                list.set_selection_mode(gtk4::SelectionMode::None);
                list.add_css_class("progopad-flat-list");
                for (label, keys) in matching {
                    let row = adw::ActionRow::builder().title(*label).build();
                    let badge = gtk4::Label::new(Some(keys));
                    badge.add_css_class("progopad-kbd-badge");
                    badge.set_valign(gtk4::Align::Center);
                    row.add_suffix(&badge);
                    list.append(&row);
                }
                box_ref.append(&list);
            }
        }
    };

    populate("");
    search.connect_search_changed(move |entry| {
        populate(&entry.text());
    });

    dialog.set_focus(Some(&search));
    dialog.present(Some(parent));
}
