//! Open, Save (Ctrl+S for disk files), Save As (with unencrypted warning), and file drag-and-drop.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk4::{gdk, gio};
use libadwaita as adw;

use crate::file_formats::{
    FileEncoding, SUPPORTED_EXTENSIONS, SUPPORTED_FILENAMES, encode_file_bytes,
    file_changed_on_disk, file_display_name, is_known_binary_path, is_supported_path,
    load_external_file, unsupported_file_message, write_external_file,
};
use gtk4::glib;
use crate::tab::NoteTab;
use crate::text_stats::{LineEnding, compute_stats};
use crate::window::{WindowState, create_tab};

pub fn connect_file_drop(state: &Rc<WindowState>, root: &gtk4::Box) {
    let drop_target = gtk4::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    drop_target.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let s = Rc::downgrade(state);
    drop_target.connect_drop(move |_, value, _, _| {
        let (Ok(file_list), Some(state)) = (value.get::<gdk::FileList>(), s.upgrade()) else {
            return false;
        };
        let mut handled = false;
        for file in file_list.files() {
            if let Some(path) = file.path() {
                open_external_path(&state, path);
                handled = true;
            }
        }
        handled
    });
    root.add_controller(drop_target);
}

pub fn show_open_file_dialog(state: &Rc<WindowState>) {
    let filters = build_file_filters();
    let default_filter = filters
        .item(0)
        .and_then(|o| o.downcast::<gtk4::FileFilter>().ok());
    let dialog = gtk4::FileDialog::builder()
        .title("Open File")
        .modal(true)
        .filters(&filters)
        .build();
    if let Some(filter) = default_filter {
        dialog.set_default_filter(Some(&filter));
    }

    let s = Rc::downgrade(state);
    dialog.open(Some(&state.window), gio::Cancellable::NONE, move |res| {
        let Some(state) = s.upgrade() else {
            return;
        };
        match res {
            Ok(file) => {
                if let Some(path) = file.path() {
                    open_external_path(&state, path);
                }
            }
            Err(err) => {
                if err.kind::<gtk4::DialogError>() != Some(gtk4::DialogError::Dismissed) {
                    show_error_dialog(
                        &state.window,
                        "Could Not Open File Dialog",
                        &err.to_string(),
                    );
                }
            }
        }
    });
}

pub fn open_external_path(state: &Rc<WindowState>, path: PathBuf) {
    if is_known_binary_path(&path) {
        show_error_dialog(
            &state.window,
            "Unsupported File",
            &unsupported_file_message(&path),
        );
        return;
    }

    let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    // If already open in a tab, switch straight to it.
    if let Some(existing) = state
        .tabs
        .borrow()
        .iter()
        .find(|t| {
            t.external_file
                .borrow()
                .as_ref()
                .is_some_and(|info| info.path == canonical)
        })
        .cloned()
    {
        state.tab_view.set_selected_page(&existing.page);
        state.scroll_tab_into_view(&existing);
        existing.view.grab_focus();
        return;
    }

    let (doc, info) = match load_external_file(&path) {
        Ok(loaded) => loaded,
        Err(msg) => {
            show_error_dialog(&state.window, "Could Not Open File", &msg);
            return;
        }
    };

    // Reuse the active tab if it is a fresh blank note; otherwise open a new tab.
    let target_tab = if let Some(active) = state.active_tab()
        && active.external_file.borrow().is_none()
        && active.buffer.char_count() == 0
        && active.custom_title.borrow().is_none()
    {
        active
    } else {
        create_tab(state)
    };

    target_tab.preferred_line_ending.set(doc.line_ending);
    target_tab.load_text_clean(&doc.text);
    target_tab.set_external_file(Some(info));
    target_tab.needs_db_save.set(true);
    let stats = compute_stats(&doc.text);
    target_tab.stats.set(stats);

    state.tab_view.set_selected_page(&target_tab.page);
    state.update_status_cursor(&target_tab);
    state.update_status_stats(stats);
    state.update_status_file_info(&target_tab);
    state.update_selection_display(&target_tab);
    state.scroll_tab_into_view(&target_tab);
    state.schedule_autosave();
    target_tab.view.grab_focus();
}

/// Copies an opened disk file into a brand-new encrypted internal note without deleting the original.
pub fn copy_tab_into_notes(state: &Rc<WindowState>, tab_id: u64) {
    let Some(source) = state.tab_by_id(tab_id) else {
        return;
    };
    let text = source.full_text();
    let title = format!("{} (copy)", source.current_title());
    let new_tab = create_tab(state);
    new_tab.load_text_clean(&text);
    new_tab.set_custom_title(Some(title));
    new_tab.needs_db_save.set(true);
    let stats = compute_stats(&text);
    new_tab.stats.set(stats);
    state.update_status_stats(stats);
    state.update_status_file_info(&new_tab);
    state.autosave_all_now();
    state.show_toast("Encrypted copy created in notes.");
    new_tab.view.grab_focus();
}

/// Writes an opened disk file back to its original path (invoked via Ctrl+S).
/// For notes with no disk path yet, opens Save As… with the unencrypted warning.
pub fn save_tab(state: &Rc<WindowState>, tab_id: u64) {
    let Some(tab) = state.tab_by_id(tab_id) else {
        return;
    };
    let existing = tab.external_file.borrow().clone();
    let Some(info) = existing else {
        prompt_save_tab_as(state, tab_id);
        return;
    };

    if file_changed_on_disk(&info) {
        let name = file_display_name(&info.path);
        let dialog = adw::AlertDialog::builder()
            .heading("File Changed on Disk")
            .body(format!(
                "“{name}” was modified by another program since you opened it.\n\n\
                 Reloading will replace your edits in this tab. Overwriting will replace the file on disk."
            ))
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("reload", "Reload from Disk");
        dialog.add_response("overwrite", "Overwrite");
        dialog.set_response_appearance("overwrite", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");

        let s = Rc::downgrade(state);
        dialog.connect_response(None, move |_, response| {
            let Some(state) = s.upgrade() else {
                return;
            };
            let Some(tab) = state.tab_by_id(tab_id) else {
                return;
            };
            match response {
                "reload" => match load_external_file(&info.path) {
                    Ok((doc, reloaded_info)) => {
                        tab.preferred_line_ending.set(doc.line_ending);
                        tab.load_text_clean(&doc.text);
                        tab.set_external_file(Some(reloaded_info));
                        let stats = compute_stats(&doc.text);
                        tab.stats.set(stats);
                        if state.active_tab().is_some_and(|a| a.id == tab.id) {
                            state.update_status_cursor(&tab);
                            state.update_status_stats(stats);
                            state.update_status_file_info(&tab);
                        }
                    }
                    Err(msg) => {
                        show_error_dialog(&state.window, "Could Not Reload File", &msg);
                    }
                },
                "overwrite" => {
                    perform_write_to_disk(&state, &tab, &info.path, info.encoding);
                }
                _ => {}
            }
        });
        dialog.present(Some(&state.window));
        return;
    }

    perform_write_to_disk(state, &tab, &info.path, info.encoding);
}

pub fn prompt_save_tab_as(state: &Rc<WindowState>, tab_id: u64) {
    let dialog = adw::AlertDialog::builder()
        .heading("Save a Plain-Text Copy?")
        .body("Your note stays encrypted inside Lx Notepad.\n\nThe copy you save to your computer will not be encrypted, so anyone who can open that file can read it.")
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Save As…");
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    dialog.connect_response(None, move |_, response| {
        if response == "save" {
            let s_idle = s.clone();
            // Defer opening the native file chooser until the alert dialog finishes closing.
            glib::idle_add_local_once(move || {
                if let Some(state) = s_idle.upgrade() {
                    show_save_as_file_dialog(&state, tab_id);
                }
            });
        }
    });
    dialog.present(Some(&state.window));
}

fn show_save_as_file_dialog(state: &Rc<WindowState>, tab_id: u64) {
    let Some(tab) = state.tab_by_id(tab_id) else {
        return;
    };
    let filters = build_file_filters();
    let default_filter = filters
        .item(0)
        .and_then(|o| o.downcast::<gtk4::FileFilter>().ok());
    let dialog = gtk4::FileDialog::builder()
        .title("Save As")
        .modal(true)
        .initial_name(suggest_save_filename(&tab))
        .filters(&filters)
        .build();
    if let Some(filter) = default_filter {
        dialog.set_default_filter(Some(&filter));
    }

    if let Some(info) = tab.external_file.borrow().as_ref()
        && let Some(parent) = info.path.parent()
    {
        dialog.set_initial_folder(Some(&gio::File::for_path(parent)));
    }

    let s = Rc::downgrade(state);
    dialog.save(Some(&state.window), gio::Cancellable::NONE, move |res| {
        let Some(state) = s.upgrade() else {
            return;
        };
        match res {
            Ok(file) => {
                let Some(mut path) = file.path() else {
                    show_error_dialog(
                        &state.window,
                        "Could Not Save File",
                        "Selected location is not a local file path.",
                    );
                    return;
                };
                let Some(tab) = state.tab_by_id(tab_id) else {
                    return;
                };
                if path.extension().is_none() && !is_supported_path(&path) {
                    path.set_extension("txt");
                } else if is_known_binary_path(&path) {
                    show_error_dialog(
                        &state.window,
                        "Unsupported File Format",
                        &unsupported_file_message(&path),
                    );
                    return;
                }
                let encoding = tab
                    .external_file
                    .borrow()
                    .as_ref()
                    .map(|i| i.encoding)
                    .unwrap_or(FileEncoding::Utf8);
                perform_write_to_disk(&state, &tab, &path, encoding);
            }
            Err(err) => {
                if err.kind::<gtk4::DialogError>() != Some(gtk4::DialogError::Dismissed) {
                    show_error_dialog(
                        &state.window,
                        "Could Not Open Save Dialog",
                        &err.to_string(),
                    );
                }
            }
        }
    });
}

fn perform_write_to_disk(
    state: &Rc<WindowState>,
    tab: &Rc<NoteTab>,
    path: &Path,
    encoding: FileEncoding,
) {
    let text = tab.full_text();
    let eol = target_line_ending_for_save(tab, &text);
    let bytes = encode_file_bytes(&text, encoding, eol);
    match write_external_file(path, &bytes, encoding) {
        Ok(new_info) => {
            let name = file_display_name(&new_info.path);
            tab.preferred_line_ending.set(eol);
            tab.set_external_file(Some(new_info));
            tab.needs_db_save.set(true);
            let stats = compute_stats(&text);
            tab.stats.set(stats);
            if state.active_tab().is_some_and(|a| a.id == tab.id) {
                state.update_status_stats(stats);
                state.update_status_file_info(tab);
            }
            state.schedule_autosave();
            state.show_toast(&format!("Saved “{name}”."));
        }
        Err(msg) => {
            show_error_dialog(&state.window, "Could Not Save File", &msg);
        }
    }
}

fn build_file_filters() -> gio::ListStore {
    let store = gio::ListStore::new::<gtk4::FileFilter>();

    let supported = gtk4::FileFilter::new();
    supported.set_name(Some("Supported plain-text files (58 formats + dotfiles)"));
    for ext in SUPPORTED_EXTENSIONS {
        supported.add_suffix(ext);
        supported.add_suffix(&ext.to_ascii_uppercase());
    }
    for name in SUPPORTED_FILENAMES {
        supported.add_pattern(name);
        if !name.starts_with('.') {
            supported.add_pattern(&name.to_ascii_uppercase());
            let mut chars = name.chars();
            if let Some(first) = chars.next() {
                let capitalized = format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
                supported.add_pattern(&capitalized);
            }
        }
    }
    store.append(&supported);

    let all = gtk4::FileFilter::new();
    all.set_name(Some("All files"));
    all.add_pattern("*");
    store.append(&all);

    store
}

fn show_error_dialog(parent: &adw::ApplicationWindow, heading: &str, body: &str) {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.add_response("ok", "OK");
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("ok");
    dialog.present(Some(parent));
}

fn suggest_save_filename(tab: &NoteTab) -> String {
    if let Some(info) = tab.external_file.borrow().as_ref() {
        return file_display_name(&info.path);
    }
    let raw = tab.current_title();
    let sanitized: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let trimmed = sanitized.trim().trim_matches('…').trim();
    let base = if trimmed.is_empty() {
        "Untitled"
    } else {
        trimmed
    };
    let candidate = PathBuf::from(base);
    if is_supported_path(&candidate) {
        base.to_string()
    } else {
        format!("{base}.txt")
    }
}

fn target_line_ending_for_save(tab: &NoteTab, current_text: &str) -> LineEnding {
    let preferred = tab.preferred_line_ending.get();
    if preferred != LineEnding::Mixed {
        return preferred;
    }
    compute_stats(current_text).line_ending
}
