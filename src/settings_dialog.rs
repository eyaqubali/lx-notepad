//! Settings dialog (`Ctrl+,`): Appearance/Editor, Security/Privacy, Backup/Restore, Default App.

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use adw::prelude::*;
use gtk4::{gio, glib};
use libadwaita as adw;
use zeroize::Zeroizing;

use crate::crypto::{VaultHeader, create_encrypted_backup, decrypt_encrypted_backup, remove_auto_key_file};
use crate::hardening::{ensure_secure_file, tighten_db_permissions};
use crate::keyring;
use crate::mime_defaults::{
    DESKTOP_ID, FORMAT_MIMES, is_app_default, is_sandboxed, remove_default_handler,
    set_default_handler,
};
use crate::spellcheck;
use crate::window::{ThemeChoice, WindowState};

pub fn show_settings_dialog(state: &Rc<WindowState>) {
    show_settings_dialog_on_page(state, "editor");
}

pub fn show_settings_dialog_on_page(state: &Rc<WindowState>, initial_page: &str) {
    let dialog = adw::Dialog::builder()
        .title("Settings")
        .content_width(780)
        .content_height(470)
        .follows_content_size(false)
        .build();

    let pages: [(&str, &str, &str, adw::PreferencesPage); 4] = [
        ("editor", "Editor", "document-edit-symbolic", build_editor_page(state)),
        ("security", "Security", "security-high-symbolic", build_security_page(state, &dialog)),
        ("backup", "Backup", "drive-harddisk-symbolic", build_backup_page(state, &dialog)),
        (
            "defaults",
            "Default App",
            "document-open-symbolic",
            build_default_app_page(state, &dialog),
        ),
    ];

    let root = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);

    // Left sidebar navigation panel
    let sidebar = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    sidebar.set_width_request(192);
    sidebar.set_hexpand(false);
    sidebar.set_vexpand(true);
    sidebar.add_css_class("progopad-settings-sidebar");

    let sidebar_title = gtk4::Label::new(Some("Settings"));
    sidebar_title.set_halign(gtk4::Align::Start);
    sidebar_title.add_css_class("progopad-settings-title");
    sidebar.append(&sidebar_title);

    let nav_list = gtk4::ListBox::new();
    nav_list.set_selection_mode(gtk4::SelectionMode::Single);
    nav_list.add_css_class("navigation-sidebar");
    nav_list.add_css_class("progopad-settings-nav");

    let stack = gtk4::Stack::new();
    stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    stack.set_transition_duration(140);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    let header_title = adw::WindowTitle::new("Editor", "");
    let header_bar = adw::HeaderBar::builder()
        .show_start_title_buttons(false)
        .show_end_title_buttons(true)
        .title_widget(&header_title)
        .build();

    let mut page_meta: Vec<(&'static str, &'static str)> = Vec::with_capacity(pages.len());
    for (id, label, icon_name, page) in pages {
        let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        row_box.set_margin_start(6);
        row_box.set_margin_end(6);
        row_box.set_margin_top(6);
        row_box.set_margin_bottom(6);

        let icon = gtk4::Image::from_icon_name(icon_name);
        icon.set_pixel_size(16);
        let text = gtk4::Label::new(Some(label));
        text.set_halign(gtk4::Align::Start);
        text.set_hexpand(true);
        row_box.append(&icon);
        row_box.append(&text);

        let row = gtk4::ListBoxRow::new();
        row.set_child(Some(&row_box));
        nav_list.append(&row);

        stack.add_named(&page, Some(id));
        page_meta.push((id, label));
    }

    sidebar.append(&nav_list);

    let sep = gtk4::Separator::new(gtk4::Orientation::Vertical);

    let content_view = adw::ToolbarView::new();
    content_view.set_hexpand(true);
    content_view.set_vexpand(true);
    content_view.add_top_bar(&header_bar);
    content_view.set_content(Some(&stack));

    let initial_idx = page_meta
        .iter()
        .position(|(id, _)| *id == initial_page)
        .unwrap_or(0) as i32;

    let stack_for_nav = stack.clone();
    let title_for_nav = header_title.clone();
    nav_list.connect_row_selected(move |_, row| {
        if let Some(row) = row
            && let Some((id, label)) = page_meta.get(row.index().max(0) as usize)
        {
            stack_for_nav.set_visible_child_name(id);
            title_for_nav.set_title(label);
        }
    });

    if let Some(target_row) = nav_list.row_at_index(initial_idx) {
        nav_list.select_row(Some(&target_row));
    }

    root.append(&sidebar);
    root.append(&sep);
    root.append(&content_view);

    dialog.set_child(Some(&root));
    dialog.present(Some(&state.window));
}

fn build_editor_page(state: &Rc<WindowState>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title("Editor")
        .icon_name("document-edit-symbolic")
        .build();

    // Appearance group
    let appear = adw::PreferencesGroup::builder().title("Appearance").build();
    let themes = gtk4::StringList::new(&["System", "Light", "Dark"]);
    let selected_theme = match state.theme_choice.get() {
        ThemeChoice::System => 0,
        ThemeChoice::Light => 1,
        ThemeChoice::Dark => 2,
    };
    let theme_row = adw::ComboRow::builder()
        .title("Theme")
        .model(&themes)
        .selected(selected_theme)
        .build();
    let s = Rc::downgrade(state);
    theme_row.connect_selected_notify(move |row| {
        if let Some(state) = s.upgrade() {
            let choice = match row.selected() {
                1 => ThemeChoice::Light,
                2 => ThemeChoice::Dark,
                _ => ThemeChoice::System,
            };
            state.theme_action.change_state(&choice.as_str().to_variant());
        }
    });
    appear.add(&theme_row);

    // Font picker
    let font_dialog = gtk4::FontDialog::new();
    let font_btn = gtk4::FontDialogButton::new(Some(font_dialog));
    font_btn.set_valign(gtk4::Align::Center);
    let current_font = state.font_family.borrow().clone();
    let pango_desc = gtk4::pango::FontDescription::from_string(&format!("{current_font} 11"));
    font_btn.set_font_desc(&pango_desc);

    let s = Rc::downgrade(state);
    font_btn.connect_font_desc_notify(move |btn| {
        if let (Some(state), Some(desc)) = (s.upgrade(), btn.font_desc())
            && let Some(family) = desc.family()
        {
            state.set_font_family(&family);
        }
    });
    let font_row = adw::ActionRow::builder()
        .title("Editor Font")
        .subtitle("Monospace font recommended")
        .build();
    font_row.add_suffix(&font_btn);
    appear.add(&font_row);
    page.add(&appear);

    // Behavior group
    let behavior = adw::PreferencesGroup::builder().title("Editing").build();
    let wrap_row = adw::SwitchRow::builder()
        .title("Word Wrap")
        .active(state.word_wrap.get())
        .build();
    let s = Rc::downgrade(state);
    wrap_row.connect_active_notify(move |row| {
        if let Some(state) = s.upgrade() {
            state.wrap_action.change_state(&row.is_active().to_variant());
        }
    });
    behavior.add(&wrap_row);

    let ln_row = adw::SwitchRow::builder()
        .title("Show Line Numbers")
        .active(state.line_numbers.get())
        .build();
    let s = Rc::downgrade(state);
    ln_row.connect_active_notify(move |row| {
        if let Some(state) = s.upgrade() {
            state
                .line_numbers_action
                .change_state(&row.is_active().to_variant());
        }
    });
    behavior.add(&ln_row);

    // Tab width (2 / 4 / 8)
    let tab_widths = gtk4::StringList::new(&["2 spaces", "4 spaces", "8 spaces"]);
    let width_vals = [2u32, 4, 8];
    let cur_w = state.tab_width.get();
    let sel_w = width_vals.iter().position(|&v| v == cur_w).unwrap_or(1) as u32;
    let width_row = adw::ComboRow::builder()
        .title("Tab Width")
        .model(&tab_widths)
        .selected(sel_w)
        .build();
    let s = Rc::downgrade(state);
    width_row.connect_selected_notify(move |row| {
        if let Some(state) = s.upgrade() {
            let w = width_vals.get(row.selected() as usize).copied().unwrap_or(4);
            state.set_tab_width(w);
        }
    });
    behavior.add(&width_row);

    let spaces_row = adw::SwitchRow::builder()
        .title("Insert Spaces Instead of Tabs")
        .active(state.insert_spaces.get())
        .build();
    let s = Rc::downgrade(state);
    spaces_row.connect_active_notify(move |row| {
        if let Some(state) = s.upgrade() {
            state.set_insert_spaces(row.is_active());
        }
    });
    behavior.add(&spaces_row);

    let ws_row = adw::SwitchRow::builder()
        .title("Show Whitespace & Line Endings")
        .active(state.show_whitespace.get())
        .build();
    let s = Rc::downgrade(state);
    ws_row.connect_active_notify(move |row| {
        if let Some(state) = s.upgrade() {
            state.set_show_whitespace(row.is_active());
        }
    });
    behavior.add(&ws_row);

    let pair_row = adw::SwitchRow::builder()
        .title("Auto-Pair Brackets & Quotes")
        .subtitle("Automatically closes (), [], {}, \"\", and ''")
        .active(state.auto_pair.get())
        .build();
    let s = Rc::downgrade(state);
    pair_row.connect_active_notify(move |row| {
        if let Some(state) = s.upgrade() {
            state.set_auto_pair(row.is_active());
        }
    });
    behavior.add(&pair_row);

    // Local-only spell check
    let backend = spellcheck::detect_backend();
    let spell_sub = match backend {
        Some(b) => format!("Offline only via {}", b.label()),
        None => "Install hunspell or aspell for local spell check".to_string(),
    };
    let spell_row = adw::SwitchRow::builder()
        .title("Spell Check (Local Only)")
        .subtitle(spell_sub)
        .active(state.spell_check_enabled.get())
        .sensitive(backend.is_some())
        .build();
    let s = Rc::downgrade(state);
    spell_row.connect_active_notify(move |row| {
        if let Some(state) = s.upgrade() {
            state.set_spell_check_enabled(row.is_active());
        }
    });
    behavior.add(&spell_row);
    page.add(&behavior);

    page
}

fn build_security_page(
    state: &Rc<WindowState>,
    parent: &adw::Dialog,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title("Security")
        .icon_name("security-high-symbolic")
        .build();

    let lock_group = adw::PreferencesGroup::builder()
        .title("Auto-Lock & Clipboard")
        .description("Also locks automatically on system screen lock and suspend.")
        .build();

    let idle_options = gtk4::StringList::new(&["Off", "1 minute", "5 minutes", "15 minutes", "30 minutes"]);
    let idle_secs = [0u64, 60, 300, 900, 1800];
    let current_idle = state.idle_lock_secs.get();
    let sel_idle = idle_secs.iter().position(|&v| v == current_idle).unwrap_or(2) as u32;
    let idle_row = adw::ComboRow::builder()
        .title("Auto-Lock After Idle")
        .model(&idle_options)
        .selected(sel_idle)
        .build();
    let s = Rc::downgrade(state);
    idle_row.connect_selected_notify(move |row| {
        if let Some(state) = s.upgrade() {
            let secs = idle_secs.get(row.selected() as usize).copied().unwrap_or(300);
            state.set_idle_lock_secs(secs);
        }
    });
    lock_group.add(&idle_row);

    let clip_options = gtk4::StringList::new(&["Off", "15 seconds", "30 seconds", "60 seconds", "5 minutes"]);
    let clip_secs = [0u64, 15, 30, 60, 300];
    let current_clip = state.clipboard_clear_secs.get();
    let sel_clip = clip_secs.iter().position(|&v| v == current_clip).unwrap_or(0) as u32;
    let clip_row = adw::ComboRow::builder()
        .title("Clear Clipboard After")
        .subtitle("Best effort; clipboard history managers may keep copies")
        .model(&clip_options)
        .selected(sel_clip)
        .build();
    let s = Rc::downgrade(state);
    clip_row.connect_selected_notify(move |row| {
        if let Some(state) = s.upgrade() {
            let secs = clip_secs.get(row.selected() as usize).copied().unwrap_or(0);
            state.set_clipboard_clear_secs(secs);
        }
    });
    lock_group.add(&clip_row);
    page.add(&lock_group);

    let cred_group = adw::PreferencesGroup::builder()
        .title("Vault Credentials")
        .build();

    let has_password = state.vault_header.borrow().is_some();
    if has_password {
        let change_pw_row = adw::ActionRow::builder()
            .title("Change Password…")
            .subtitle("Re-wraps your database key without rewriting notes")
            .activatable(true)
            .build();
        let s = Rc::downgrade(state);
        let p_weak = parent.downgrade();
        change_pw_row.connect_activated(move |_| {
            if let (Some(state), Some(parent)) = (s.upgrade(), p_weak.upgrade()) {
                show_change_password_dialog(&state, &parent);
            }
        });
        cred_group.add(&change_pw_row);

        let rotate_rk_row = adw::ActionRow::builder()
            .title("Generate New Recovery Key…")
            .subtitle("Replaces and invalidates your previous recovery key")
            .activatable(true)
            .build();
        let s_rk = Rc::downgrade(state);
        let p_rk = parent.downgrade();
        rotate_rk_row.connect_activated(move |_| {
            if let (Some(state), Some(parent)) = (s_rk.upgrade(), p_rk.upgrade()) {
                show_rotate_recovery_key_dialog(&state, &parent);
            }
        });
        cred_group.add(&rotate_rk_row);

        let disable_pw_row = adw::ActionRow::builder()
            .title("Disable Password (Auto-Unlock)…")
            .subtitle("Requires your current password; switches back to instant open")
            .activatable(true)
            .build();
        let s_dis = Rc::downgrade(state);
        let p_dis = parent.downgrade();
        disable_pw_row.connect_activated(move |_| {
            if let (Some(state), Some(parent)) = (s_dis.upgrade(), p_dis.upgrade()) {
                show_disable_password_dialog(&state, &parent);
            }
        });
        cred_group.add(&disable_pw_row);

        let lock_now_row = adw::ActionRow::builder()
            .title("Lock Now")
            .subtitle("Saves, closes database, clears session keyring & editor memory (Ctrl+L)")
            .activatable(true)
            .build();
        let s = Rc::downgrade(state);
        let p_weak = parent.downgrade();
        lock_now_row.connect_activated(move |_| {
            if let Some(parent) = p_weak.upgrade() {
                parent.close();
            }
            if let Some(state) = s.upgrade() {
                state.lock_vault();
            }
        });
        cred_group.add(&lock_now_row);
    } else {
        let enable_pw_row = adw::ActionRow::builder()
            .title("Enable Vault Password…")
            .subtitle("Currently in auto-unlock mode (no password). Protects against other users or stolen disks.")
            .activatable(true)
            .build();
        let s = Rc::downgrade(state);
        let p_weak = parent.downgrade();
        enable_pw_row.connect_activated(move |_| {
            if let (Some(state), Some(parent)) = (s.upgrade(), p_weak.upgrade()) {
                show_enable_password_dialog(&state, &parent);
            }
        });
        cred_group.add(&enable_pw_row);
    }
    page.add(&cred_group);

    let hardening_group = adw::PreferencesGroup::builder()
        .title("Process Hardening")
        .build();
    let h = state.hardening;
    let status_text = format!(
        "Core dumps disabled: {} · Process dumping blocked: {} · Network code: none",
        if h.core_dumps_disabled { "Yes" } else { "No" },
        if h.dumpable_disabled { "Yes" } else { "No" }
    );
    hardening_group.add(
        &adw::ActionRow::builder()
            .title("Runtime Protection")
            .subtitle(status_text)
            .build(),
    );
    let keyring_row = adw::ActionRow::builder()
        .title("Session Keyring (Remember Unlock)")
        .subtitle("Checking Secret Service…")
        .build();
    let kr_weak = keyring_row.downgrade();
    glib::spawn_future_local(async move {
        let avail = gio::spawn_blocking(keyring::is_available)
            .await
            .unwrap_or(false);
        if let Some(row) = kr_weak.upgrade() {
            row.set_subtitle(if avail {
                "Available — password unlocks once per Linux login session"
            } else {
                "Not available on this desktop — password mode will ask on each launch"
            });
        }
    });
    hardening_group.add(&keyring_row);
    page.add(&hardening_group);

    page
}

fn show_change_password_dialog(state: &Rc<WindowState>, parent: &adw::Dialog) {
    let dialog = adw::AlertDialog::builder()
        .heading("Change Vault Password")
        .body("Enter a new password (at least 8 characters).")
        .build();
    let box_inputs = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    let pw1 = gtk4::PasswordEntry::builder()
        .placeholder_text("New password")
        .show_peek_icon(true)
        .build();
    let pw2 = gtk4::PasswordEntry::builder()
        .placeholder_text("Confirm new password")
        .show_peek_icon(true)
        .build();
    box_inputs.append(&pw1);
    box_inputs.append(&pw2);
    dialog.set_extra_child(Some(&box_inputs));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Change Password");
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    dialog.connect_response(None, move |_, resp| {
        if resp != "save" {
            return;
        }
        let p1 = Zeroizing::new(pw1.text().to_string());
        let p2 = Zeroizing::new(pw2.text().to_string());
        let Some(state) = s.upgrade() else {
            return;
        };
        if p1.chars().count() < 8 || *p1 != *p2 {
            state.show_toast("Passwords must match and be at least 8 characters.");
            return;
        }
        let Some(mut header) = state.vault_header.borrow().clone() else {
            return;
        };
        let Some(db_key) = state.db_key.borrow().clone() else {
            return;
        };
        let vault_path = state.vault_path();
        if let Ok(()) = header.replace_password(&db_key, &p1)
            && header.save_to_file(&vault_path).is_ok()
        {
            *state.vault_header.borrow_mut() = Some(header);
            state.show_toast("Password updated.");
        } else {
            state.show_toast("Could not update password.");
        }
    });
    dialog.present(Some(parent));
}

fn show_disable_password_dialog(state: &Rc<WindowState>, parent: &adw::Dialog) {
    let dialog = adw::AlertDialog::builder()
        .heading("Disable Vault Password?")
        .body("Enter your current password to switch to Auto-Unlock mode.\n\nYour database stays SQLCipher-encrypted on disk, but anyone with access to your Linux user account or home folder will be able to open it.")
        .build();
    let pw = gtk4::PasswordEntry::builder()
        .placeholder_text("Current password")
        .show_peek_icon(true)
        .activates_default(true)
        .build();
    dialog.set_extra_child(Some(&pw));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("disable", "Disable Password");
    dialog.set_response_appearance("disable", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    dialog.connect_response(None, move |_, resp| {
        if resp != "disable" {
            return;
        }
        let entered = Zeroizing::new(pw.text().to_string());
        let Some(state) = s.upgrade() else {
            return;
        };
        let Some(header) = state.vault_header.borrow().clone() else {
            return;
        };
        let vault_path = state.vault_path();
        let auto_path = state.auto_key_path();
        let s2 = Rc::downgrade(&state);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let verified_key = header.unlock_with_password(&entered)?;
                verified_key.save_auto_key(&auto_path)?;
                let _ = fs::remove_file(&vault_path);
                keyring::clear_session_key();
                Ok::<_, crate::crypto::CryptoError>(verified_key)
            })
            .await;
            if let Some(state) = s2.upgrade() {
                match result {
                    Ok(Ok(key)) => {
                        *state.vault_header.borrow_mut() = None;
                        *state.db_key.borrow_mut() = Some(key);
                        state.show_toast("Password disabled — Lx Notepad will auto-unlock.");
                    }
                    Ok(Err(e)) => state.show_toast(&e.to_string()),
                    Err(_) => state.show_toast("Could not verify password."),
                }
            }
        });
    });
    dialog.present(Some(parent));
}

fn show_enable_password_dialog(state: &Rc<WindowState>, parent: &adw::Dialog) {
    let dialog = adw::AlertDialog::builder()
        .heading("Enable Vault Password")
        .body("Set a password (at least 8 characters) to lock Lx Notepad with Argon2id + XChaCha20-Poly1305 and remove the auto-unlock key file.")
        .build();
    let box_inputs = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    let pw1 = gtk4::PasswordEntry::builder()
        .placeholder_text("New password")
        .show_peek_icon(true)
        .build();
    let pw2 = gtk4::PasswordEntry::builder()
        .placeholder_text("Confirm password")
        .show_peek_icon(true)
        .build();
    box_inputs.append(&pw1);
    box_inputs.append(&pw2);
    dialog.set_extra_child(Some(&box_inputs));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("enable", "Enable Password");
    dialog.set_response_appearance("enable", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("enable"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    let p_weak = parent.downgrade();
    dialog.connect_response(None, move |_, resp| {
        if resp != "enable" {
            return;
        }
        let p1 = Zeroizing::new(pw1.text().to_string());
        let p2 = Zeroizing::new(pw2.text().to_string());
        let Some(state) = s.upgrade() else {
            return;
        };
        if p1.chars().count() < 8 || *p1 != *p2 {
            state.show_toast("Passwords must match and be at least 8 characters.");
            return;
        }
        let Some(db_key) = state.db_key.borrow().clone() else {
            return;
        };
        let Ok((mut header, _, _)) = VaultHeader::create_new(&p1) else {
            state.show_toast("Could not create password header.");
            return;
        };
        let Ok(()) = header.replace_password(&db_key, &p1) else {
            state.show_toast("Could not wrap database key.");
            return;
        };
        let Ok(new_rk) = header.rotate_recovery_key(&db_key) else {
            state.show_toast("Could not create recovery key.");
            return;
        };
        if header.save_to_file(&state.vault_path()).is_err() {
            state.show_toast("Could not save vault header.");
            return;
        }
        remove_auto_key_file(&state.auto_key_path());
        *state.vault_header.borrow_mut() = Some(header);

        let key_str = new_rk.display_string();
        let info = adw::AlertDialog::builder()
            .heading("Password Enabled — Save Recovery Key")
            .body("Auto-unlock is now disabled. Save this one-time recovery key somewhere safe:")
            .build();
        let lbl = gtk4::Label::new(Some(&key_str));
        lbl.set_selectable(true);
        lbl.set_wrap(true);
        lbl.add_css_class("progopad-recovery-key");
        info.set_extra_child(Some(&lbl));
        info.add_response("copy", "Copy & Close");
        info.add_response("ok", "Done");
        info.set_default_response(Some("ok"));
        let key_copy = key_str.to_string();
        let s2 = Rc::downgrade(&state);
        info.connect_response(None, move |_, r| {
            if r == "copy"
                && let Some(d) = gtk4::gdk::Display::default()
            {
                d.clipboard().set_text(&key_copy);
                if let Some(st) = s2.upgrade() {
                    st.schedule_clipboard_clear();
                }
            }
        });
        if let Some(p) = p_weak.upgrade() {
            info.present(Some(&p));
        }
    });
    dialog.present(Some(parent));
}

fn show_rotate_recovery_key_dialog(state: &Rc<WindowState>, parent: &adw::Dialog) {
    let Some(mut header) = state.vault_header.borrow().clone() else {
        return;
    };
    let Some(db_key) = state.db_key.borrow().clone() else {
        return;
    };
    let Ok(new_rk) = header.rotate_recovery_key(&db_key) else {
        state.show_toast("Could not generate a new recovery key.");
        return;
    };
    if header.save_to_file(&state.vault_path()).is_err() {
        state.show_toast("Could not save updated vault header.");
        return;
    }
    *state.vault_header.borrow_mut() = Some(header);

    let key_str = new_rk.display_string();
    let dialog = adw::AlertDialog::builder()
        .heading("New Recovery Key")
        .body("Your previous recovery key no longer works. Save this new key somewhere safe.")
        .build();
    let key_label = gtk4::Label::new(Some(&key_str));
    key_label.set_selectable(true);
    key_label.set_wrap(true);
    key_label.add_css_class("progopad-recovery-key");
    dialog.set_extra_child(Some(&key_label));
    dialog.add_response("copy", "Copy & Close");
    dialog.add_response("ok", "Done");
    dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("ok");

    let key_copy = key_str.to_string();
    let s = Rc::downgrade(state);
    dialog.connect_response(None, move |_, resp| {
        if resp == "copy"
            && let Some(display) = gtk4::gdk::Display::default()
        {
            display.clipboard().set_text(&key_copy);
            if let Some(state) = s.upgrade() {
                state.schedule_clipboard_clear();
            }
        }
    });
    dialog.present(Some(parent));
}

fn build_backup_page(
    state: &Rc<WindowState>,
    parent: &adw::Dialog,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title("Backup")
        .icon_name("drive-harddisk-symbolic")
        .build();

    let group = adw::PreferencesGroup::builder()
        .title("Encrypted Backup & Restore")
        .description("Backups (.ppbackup) are authenticated and encrypted with Argon2id + XChaCha20-Poly1305.")
        .build();

    let create_row = adw::ActionRow::builder()
        .title("Create Encrypted Backup…")
        .subtitle("Exports your encrypted database and vault header")
        .activatable(true)
        .build();
    let s = Rc::downgrade(state);
    let p_weak = parent.downgrade();
    create_row.connect_activated(move |_| {
        if let (Some(state), Some(parent)) = (s.upgrade(), p_weak.upgrade()) {
            prompt_backup_passphrase(&state, &parent, true);
        }
    });
    group.add(&create_row);

    let restore_row = adw::ActionRow::builder()
        .title("Restore from Encrypted Backup…")
        .subtitle("Verifies passphrase and integrity before replacing current data")
        .activatable(true)
        .build();
    let s = Rc::downgrade(state);
    let p_weak = parent.downgrade();
    restore_row.connect_activated(move |_| {
        if let (Some(state), Some(parent)) = (s.upgrade(), p_weak.upgrade()) {
            prompt_backup_passphrase(&state, &parent, false);
        }
    });
    group.add(&restore_row);

    page.add(&group);
    page
}

fn prompt_backup_passphrase(
    state: &Rc<WindowState>,
    parent: &adw::Dialog,
    is_export: bool,
) {
    let heading = if is_export {
        "Encrypt Backup"
    } else {
        "Decrypt Backup"
    };
    let body = if is_export {
        "Choose a passphrase for this backup file (at least 8 characters)."
    } else {
        "Enter the passphrase used when creating this backup."
    };
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    let pass_entry = gtk4::PasswordEntry::builder()
        .placeholder_text("Backup passphrase")
        .show_peek_icon(true)
        .activates_default(true)
        .build();
    dialog.set_extra_child(Some(&pass_entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("next", "Continue…");
    dialog.set_response_appearance("next", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("next"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    dialog.connect_response(None, move |_, resp| {
        if resp != "next" {
            return;
        }
        let pass = Zeroizing::new(pass_entry.text().to_string());
        let Some(state) = s.upgrade() else {
            return;
        };
        if is_export && pass.chars().count() < 8 {
            state.show_toast("Backup passphrase must be at least 8 characters.");
            return;
        }
        let s_idle = s.clone();
        glib::idle_add_local_once(move || {
            if let Some(state) = s_idle.upgrade() {
                if is_export {
                    run_backup_export(&state, pass);
                } else {
                    run_backup_restore(&state, pass);
                }
            }
        });
    });
    dialog.present(Some(parent));
}

fn run_backup_export(state: &Rc<WindowState>, passphrase: Zeroizing<String>) {
    state.autosave_all_now();
    if let Some(store) = state.store.borrow().as_ref() {
        store.checkpoint();
    }
    let backup_filter = gtk4::FileFilter::new();
    backup_filter.set_name(Some("Lx Notepad Backup (*.ppbackup)"));
    backup_filter.add_suffix("ppbackup");
    let all_filter = gtk4::FileFilter::new();
    all_filter.set_name(Some("All files"));
    all_filter.add_pattern("*");

    let s = Rc::downgrade(state);
    crate::file_actions::pick_save_file(
        &state.window,
        "Save Encrypted Backup",
        "lx-notepad-backup.ppbackup",
        None,
        vec![backup_filter, all_filter],
        move |dest| {
            let Some(state) = s.upgrade() else {
                return;
            };
            let vault_path = state.vault_path();
            let db_path = state.db_path();
            let pass_copy = Zeroizing::new(passphrase.to_string());
            let s2 = Rc::downgrade(&state);
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || -> Result<(), String> {
                    let vault = fs::read(&vault_path).map_err(|e| e.to_string())?;
                    let db = fs::read(&db_path).map_err(|e| e.to_string())?;
                    let archive = create_encrypted_backup(&vault, &db, &pass_copy)
                        .map_err(|e| e.to_string())?;
                    fs::write(&dest, archive).map_err(|e| e.to_string())?;
                    ensure_secure_file(&dest)?;
                    Ok(())
                })
                .await;
                if let Some(state) = s2.upgrade() {
                    match result {
                        Ok(Ok(())) => state.show_toast("Encrypted backup saved."),
                        Ok(Err(e)) => state.show_toast(&format!("Backup failed: {e}")),
                        Err(_) => state.show_toast("Backup task failed."),
                    }
                }
            });
        },
    );
}

fn run_backup_restore(state: &Rc<WindowState>, passphrase: Zeroizing<String>) {
    let backup_filter = gtk4::FileFilter::new();
    backup_filter.set_name(Some("Lx Notepad Backup (*.ppbackup)"));
    backup_filter.add_suffix("ppbackup");
    let all_filter = gtk4::FileFilter::new();
    all_filter.set_name(Some("All files"));
    all_filter.add_pattern("*");

    let s = Rc::downgrade(state);
    crate::file_actions::pick_open_file(
        &state.window,
        "Select Encrypted Backup",
        vec![backup_filter, all_filter],
        move |src| {
            let Some(state) = s.upgrade() else {
                return;
            };
            let pass_copy = Zeroizing::new(passphrase.to_string());
            let s2 = Rc::downgrade(&state);
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || -> Result<(Vec<u8>, Vec<u8>), String> {
                    let archive = fs::read(&src).map_err(|e| e.to_string())?;
                    decrypt_encrypted_backup(&archive, &pass_copy).map_err(|e| e.to_string())
                })
                .await;
                let Some(state) = s2.upgrade() else {
                    return;
                };
                match result {
                    Ok(Ok((vault_bytes, db_bytes))) => {
                        state.lock_vault();
                        let vault_path = state.vault_path();
                        let db_path = state.db_path();
                        // Remove stale WAL/SHM sidecars before replacing main DB file.
                        for suffix in ["-wal", "-shm", "-journal"] {
                            let mut p = db_path.as_os_str().to_os_string();
                            p.push(suffix);
                            let _ = fs::remove_file(p);
                        }
                        let write_ok = fs::write(&vault_path, vault_bytes).is_ok()
                            && fs::write(&db_path, db_bytes).is_ok();
                        let _ = ensure_secure_file(&vault_path);
                        tighten_db_permissions(&db_path);
                        if write_ok {
                            crate::vault_ui::present_vault_screen(&state);
                            state.show_toast("Backup restored. Unlock with the backup's vault password.");
                        } else {
                            state.show_toast("Could not write restored backup files.");
                        }
                    }
                    Ok(Err(e)) => state.show_toast(&format!("Restore failed: {e}")),
                    Err(_) => state.show_toast("Restore task failed."),
                }
            });
        },
    );
}

fn build_default_app_page(
    state: &Rc<WindowState>,
    parent: &adw::Dialog,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title("Default App")
        .icon_name("document-open-symbolic")
        .build();

    let sandboxed = is_sandboxed();
    let desc = if sandboxed {
        "You are running inside a Snap or Flatpak sandbox. Default file associations are managed by your system Settings or File Manager. All 58 formats + 15 dotfiles still open inside Lx Notepad."
    } else {
        "Everyday notepad, subtitle, doc, diff, and unassigned formats are enabled once automatically on first launch (assigned code/browser editors are left untouched). Toggle any format ON or OFF below and click Apply Defaults."
    };

    let actions_group = adw::PreferencesGroup::builder()
        .title("Plain-Text Format Associations")
        .description(desc)
        .build();

    let select_all_btn = gtk4::Button::with_label("Select All");
    let clear_all_btn = gtk4::Button::with_label("Clear All");
    let apply_btn = gtk4::Button::with_label("Apply Defaults");
    apply_btn.add_css_class("suggested-action");
    select_all_btn.set_sensitive(!sandboxed);
    clear_all_btn.set_sensitive(!sandboxed);
    apply_btn.set_sensitive(!sandboxed);

    let btn_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_row.set_margin_top(6);
    btn_row.set_margin_bottom(4);
    btn_row.append(&select_all_btn);
    btn_row.append(&clear_all_btn);
    let spacer = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    btn_row.append(&spacer);
    btn_row.append(&apply_btn);
    actions_group.add(&btn_row);
    page.add(&actions_group);

    let list_group = adw::PreferencesGroup::builder().build();
    let checks: Rc<RefCell<Vec<(&'static str, gtk4::CheckButton)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let syncing = Rc::new(std::cell::Cell::new(false));

    for entry in FORMAT_MIMES {
        let subtitle = match entry.note {
            Some(note) => format!("{} — {note}", entry.mime),
            None => entry.mime.to_string(),
        };
        let row = adw::ActionRow::builder()
            .title(format!(".{}", entry.ext))
            .subtitle(glib::markup_escape_text(&subtitle))
            .build();
        let chk = gtk4::CheckButton::new();
        chk.set_valign(gtk4::Align::Center);
        chk.set_sensitive(!sandboxed);
        // Keep formats that share a MIME type (e.g., text/plain, application/yaml) in sync.
        let checks_sync = checks.clone();
        let syncing_flag = syncing.clone();
        let mime = entry.mime;
        chk.connect_toggled(move |btn| {
            if syncing_flag.get() {
                return;
            }
            syncing_flag.set(true);
            let active = btn.is_active();
            for (other_mime, other_chk) in checks_sync.borrow().iter() {
                if *other_mime == mime && other_chk != btn {
                    other_chk.set_active(active);
                }
            }
            syncing_flag.set(false);
        });
        row.add_prefix(&chk);
        row.set_activatable_widget(Some(&chk));
        checks.borrow_mut().push((entry.mime, chk));
        list_group.add(&row);
    }
    page.add(&list_group);

    let extra_group = adw::PreferencesGroup::builder()
        .title("Dotfiles, Extensionless & Unknown Text Files")
        .description("Also opens README, LICENSE, NOTICE, CHANGELOG, AUTHORS, Makefile, Dockerfile, Containerfile, .gitignore, .gitattributes, .dockerignore, .env, .bashrc, .zshrc, .profile, and any valid UTF-8/UTF-16 plain-text file (up to 50 MiB). Right-click any file in Files → Open With… to assign it without changing other editors.")
        .build();
    page.add(&extra_group);

    // Load current OS defaults off the main thread so Settings opens instantaneously!
    if !sandboxed {
        let checks_bg = checks.clone();
        let syncing_bg = syncing.clone();
        glib::spawn_future_local(async move {
            let unique_mimes: Vec<&'static str> = {
                let mut seen = std::collections::HashSet::new();
                FORMAT_MIMES
                    .iter()
                    .map(|e| e.mime)
                    .filter(|m| seen.insert(*m))
                    .collect()
            };
            let result = gio::spawn_blocking(move || {
                let mut defaults = std::collections::HashMap::new();
                for mime in unique_mimes {
                    defaults.insert(mime, is_app_default(mime));
                }
                defaults
            })
            .await;
            if let Ok(defaults) = result {
                syncing_bg.set(true);
                for (mime, chk) in checks_bg.borrow().iter() {
                    if let Some(&is_def) = defaults.get(mime) {
                        chk.set_active(is_def);
                    }
                }
                syncing_bg.set(false);
            }
        });
    }

    let c1 = checks.clone();
    let sy1 = syncing.clone();
    select_all_btn.connect_clicked(move |_| {
        sy1.set(true);
        for (_, chk) in c1.borrow().iter() {
            chk.set_active(true);
        }
        sy1.set(false);
    });
    let c2 = checks.clone();
    let sy2 = syncing.clone();
    clear_all_btn.connect_clicked(move |_| {
        sy2.set(true);
        for (_, chk) in c2.borrow().iter() {
            chk.set_active(false);
        }
        sy2.set(false);
    });
    let s = Rc::downgrade(state);
    let p = parent.downgrade();
    apply_btn.connect_clicked(move |btn| {
        let mut seen = std::collections::HashSet::new();
        let mut to_enable: Vec<&'static str> = Vec::new();
        let mut to_disable: Vec<&'static str> = Vec::new();
        for (mime, chk) in checks.borrow().iter() {
            if seen.insert(*mime) {
                if chk.is_active() {
                    to_enable.push(*mime);
                } else {
                    to_disable.push(*mime);
                }
            }
        }
        btn.set_sensitive(false);
        let btn_weak = btn.downgrade();
        let s2 = s.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let mut enabled = 0usize;
                let mut disabled = 0usize;
                let mut errors = 0usize;
                for mime in to_enable {
                    match set_default_handler(mime, DESKTOP_ID) {
                        Ok(()) => enabled += 1,
                        Err(_) => errors += 1,
                    }
                }
                for mime in to_disable {
                    match remove_default_handler(mime, DESKTOP_ID) {
                        Ok(true) => disabled += 1,
                        Ok(false) => {}
                        Err(_) => errors += 1,
                    }
                }
                (enabled, disabled, errors)
            })
            .await;
            if let Some(b) = btn_weak.upgrade() {
                b.set_sensitive(true);
            }
            if let (Ok((enabled, disabled, errors)), Some(state)) = (result, s2.upgrade()) {
                let msg = if errors == 0 {
                    if disabled > 0 {
                        format!("Defaults updated: {enabled} on, {disabled} turned off.")
                    } else {
                        format!("Applied Lx Notepad as default for {enabled} MIME type(s).")
                    }
                } else {
                    format!("Updated ({enabled} on, {disabled} off), {errors} failed. Install com.progomon.LxNotepad.desktop first.")
                };
                state.show_toast(&msg);
            }
        });
        let _ = p.upgrade();
    });

    page
}
