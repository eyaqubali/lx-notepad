//! First-run Vault Setup, One-Time Recovery Key screen, and Password/Recovery Unlock screen.

use std::rc::Rc;

use adw::prelude::*;
use gtk4::{gdk, gio, glib};
use libadwaita as adw;
use zeroize::Zeroizing;

use crate::crypto::{DbKey, RecoveryKey, VaultHeader};
use crate::window::{WindowState, on_vault_unlocked};

/// Shows the appropriate screen inside `state.vault_container` (`setup` or `unlock`).
pub fn present_vault_screen(state: &Rc<WindowState>) {
    let container = &state.vault_container;
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
    if state.vault_path().exists() {
        container.append(&build_unlock_card(state));
    } else {
        container.append(&build_setup_card(state));
    }
}

fn centered_card(app_icon: gtk4::Image) -> (gtk4::Box, gtk4::Box) {
    let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    outer.set_hexpand(true);
    outer.set_vexpand(true);
    outer.set_valign(gtk4::Align::Center);
    outer.set_halign(gtk4::Align::Center);

    let card = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    card.add_css_class("progopad-vault-card");
    card.set_width_request(390);
    app_icon.set_halign(gtk4::Align::Center);
    app_icon.set_margin_bottom(4);
    card.append(&app_icon);
    outer.append(&card);
    (outer, card)
}

fn build_setup_card(state: &Rc<WindowState>) -> gtk4::Box {
    let (outer, card) = centered_card(crate::window::load_app_icon_widget(52));
    card.set_width_request(470);

    let heading = gtk4::Label::new(Some("Welcome to Lx Notepad"));
    heading.add_css_class("title-2");
    card.append(&heading);

    let intro = gtk4::Label::new(Some(
        "Choose how you want to open your notes. You can change this anytime in Settings → Security.",
    ));
    intro.set_wrap(true);
    intro.set_justify(gtk4::Justification::Center);
    intro.add_css_class("dim-label");
    card.append(&intro);

    // --- Choice view (default first-run screen) ---
    let choice_box = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    choice_box.set_margin_top(6);

    // Option 1: Password protection ON
    let pw_info_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    pw_info_box.add_css_class("progopad-choice-section");
    let pw_title = gtk4::Label::new(Some("Use a Password (Lock On)"));
    pw_title.set_xalign(0.0);
    pw_title.add_css_class("heading");
    let pw_desc = gtk4::Label::new(Some(
        "• Notes stay locked behind your password + a one-time recovery key.\n\
         • Protects your notes if someone accesses your PC or steals the disk.\n\
         • With GNOME Keyring, you only unlock once per Linux login session — quick close & reopen will not ask again.\n\
         • Locks on Ctrl+L, screen lock, suspend, or logout.",
    ));
    pw_desc.set_xalign(0.0);
    pw_desc.set_wrap(true);
    pw_desc.add_css_class("dim-label");
    let choose_pw_btn = gtk4::Button::builder()
        .label("Set a Password…")
        .margin_top(6)
        .build();
    choose_pw_btn.add_css_class("suggested-action");
    choose_pw_btn.add_css_class("pill");
    pw_info_box.append(&pw_title);
    pw_info_box.append(&pw_desc);
    pw_info_box.append(&choose_pw_btn);
    choice_box.append(&pw_info_box);

    let sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);
    sep.set_margin_top(2);
    sep.set_margin_bottom(2);
    choice_box.append(&sep);

    // Option 2: Skip password (Auto-Unlock)
    let skip_info_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    skip_info_box.add_css_class("progopad-choice-section");
    let skip_title = gtk4::Label::new(Some("Skip Password (Auto-Unlock)"));
    skip_title.set_xalign(0.0);
    skip_title.add_css_class("heading");
    let skip_desc = gtk4::Label::new(Some(
        "• Opens instantly every time with no password prompt.\n\
         • Database stays SQLCipher-encrypted using a private local key file (0600).\n\
         • Does NOT stop someone who already has access to your Linux login or home folder from reading your notes.",
    ));
    skip_desc.set_xalign(0.0);
    skip_desc.set_wrap(true);
    skip_desc.add_css_class("dim-label");
    let skip_btn = gtk4::Button::builder()
        .label("Skip & Open Now")
        .margin_top(6)
        .build();
    skip_btn.add_css_class("pill");
    skip_info_box.append(&skip_title);
    skip_info_box.append(&skip_desc);
    skip_info_box.append(&skip_btn);
    choice_box.append(&skip_info_box);

    // --- Password entry form (shown when user clicks "Set a Password…") ---
    let form_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    form_box.set_visible(false);
    form_box.set_margin_top(4);

    let pw_entry = gtk4::PasswordEntry::builder()
        .placeholder_text("New password (at least 8 characters)")
        .show_peek_icon(true)
        .build();
    let confirm_entry = gtk4::PasswordEntry::builder()
        .placeholder_text("Confirm password")
        .show_peek_icon(true)
        .activates_default(true)
        .build();
    form_box.append(&pw_entry);
    form_box.append(&confirm_entry);

    let err_label = gtk4::Label::new(Some(""));
    err_label.add_css_class("error");
    err_label.set_wrap(true);
    err_label.set_visible(false);
    form_box.append(&err_label);

    let spinner = gtk4::Spinner::new();
    spinner.set_visible(false);

    let back_btn = gtk4::Button::with_label("Back");
    back_btn.add_css_class("flat");

    let create_btn = gtk4::Button::builder()
        .label("Create Vault")
        .hexpand(true)
        .build();
    create_btn.add_css_class("suggested-action");
    create_btn.add_css_class("pill");

    let btn_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_row.append(&back_btn);
    btn_row.append(&create_btn);
    btn_row.append(&spinner);
    form_box.append(&btn_row);

    card.append(&choice_box);
    card.append(&form_box);

    // Toggle between choice view and password form.
    let cb_show = choice_box.clone();
    let fb_show = form_box.clone();
    let pw_focus = pw_entry.clone();
    choose_pw_btn.connect_clicked(move |_| {
        cb_show.set_visible(false);
        fb_show.set_visible(true);
        pw_focus.grab_focus();
    });

    let cb_back = choice_box;
    let fb_back = form_box;
    let err_clear = err_label.clone();
    back_btn.connect_clicked(move |_| {
        fb_back.set_visible(false);
        cb_back.set_visible(true);
        err_clear.set_visible(false);
    });

    // Skip immediately creates the 0600 auto-unlock key and opens Lx Notepad.
    let s_skip = Rc::downgrade(state);
    skip_btn.connect_clicked(move |_| {
        let Some(state) = s_skip.upgrade() else {
            return;
        };
        let Ok(db_key) = DbKey::generate() else {
            state.show_toast("Could not generate encryption key.");
            return;
        };
        if db_key.save_auto_key(&state.auto_key_path()).is_err() {
            state.show_toast("Could not save auto-unlock key.");
            return;
        }
        on_vault_unlocked(&state, None, db_key);
    });

    let do_create = {
        let s = Rc::downgrade(state);
        let pw = pw_entry.clone();
        let cf = confirm_entry.clone();
        let err = err_label;
        let btn = create_btn.clone();
        let spin = spinner;
        Rc::new(move || {
            let p1 = Zeroizing::new(pw.text().to_string());
            let p2 = Zeroizing::new(cf.text().to_string());
            if p1.chars().count() < 8 {
                err.set_text("Password must be at least 8 characters.");
                err.set_visible(true);
                return;
            }
            if *p1 != *p2 {
                err.set_text("Passwords do not match.");
                err.set_visible(true);
                return;
            }
            let Some(state) = s.upgrade() else {
                return;
            };
            err.set_visible(false);
            btn.set_sensitive(false);
            spin.set_visible(true);
            spin.start();

            let vault_path = state.vault_path();
            let s2 = Rc::downgrade(&state);
            let btn2 = btn.clone();
            let spin2 = spin.clone();
            let err2 = err.clone();
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(move || {
                    let (header, db_key, recovery_key) = VaultHeader::create_new(&p1)?;
                    header.save_to_file(&vault_path)?;
                    Ok::<_, crate::crypto::CryptoError>((header, db_key, recovery_key))
                })
                .await;

                spin2.stop();
                spin2.set_visible(false);
                btn2.set_sensitive(true);

                match res {
                    Ok(Ok((header, db_key, recovery_key))) => {
                        if let Some(state) = s2.upgrade() {
                            show_recovery_key_card(&state, header, db_key, recovery_key);
                        }
                    }
                    Ok(Err(e)) => {
                        err2.set_text(&e.to_string());
                        err2.set_visible(true);
                    }
                    Err(_) => {
                        err2.set_text("Vault creation task failed.");
                        err2.set_visible(true);
                    }
                }
            });
        })
    };

    let d1 = do_create.clone();
    create_btn.connect_clicked(move |_| d1());
    let d2 = do_create;
    confirm_entry.connect_activate(move |_| d2());

    outer
}

fn show_recovery_key_card(
    state: &Rc<WindowState>,
    header: VaultHeader,
    db_key: DbKey,
    recovery_key: RecoveryKey,
) {
    let container = &state.vault_container;
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    let (outer, card) = centered_card(crate::window::load_app_icon_widget(40));
    card.set_width_request(460);

    let heading = gtk4::Label::new(Some("Save Your One-Time Recovery Key"));
    heading.add_css_class("title-3");
    card.append(&heading);

    let info = gtk4::Label::new(Some(
        "This key is shown only once and is never stored. If you forget your password, this is the only way to unlock your encrypted notes.",
    ));
    info.set_wrap(true);
    info.set_justify(gtk4::Justification::Center);
    info.add_css_class("dim-label");
    card.append(&info);

    let key_str = recovery_key.display_string();
    let key_label = gtk4::Label::new(Some(&key_str));
    key_label.set_selectable(true);
    key_label.set_wrap(true);
    key_label.set_justify(gtk4::Justification::Center);
    key_label.add_css_class("progopad-recovery-key");
    card.append(&key_label);

    let copy_btn = gtk4::Button::with_label("Copy Recovery Key");
    let key_copy = key_str.to_string();
    let s_copy = Rc::downgrade(state);
    copy_btn.connect_clicked(move |btn| {
        if let Some(display) = gdk::Display::default() {
            display.clipboard().set_text(&key_copy);
            btn.set_label("Copied");
            if let Some(state) = s_copy.upgrade() {
                state.schedule_clipboard_clear();
            }
        }
    });
    card.append(&copy_btn);

    let saved_check = gtk4::CheckButton::with_label("I have saved this recovery key somewhere safe");
    card.append(&saved_check);

    let cont_btn = gtk4::Button::builder()
        .label("Open Lx Notepad")
        .sensitive(false)
        .build();
    cont_btn.add_css_class("suggested-action");
    cont_btn.add_css_class("pill");

    let cont_ref = cont_btn.clone();
    saved_check.connect_toggled(move |c| cont_ref.set_sensitive(c.is_active()));

    let header_cell = std::rc::Rc::new(std::cell::RefCell::new(Some((header, db_key))));
    let s_done = Rc::downgrade(state);
    cont_btn.connect_clicked(move |_| {
        if let (Some(state), Some((hdr, key))) = (s_done.upgrade(), header_cell.borrow_mut().take())
        {
            on_vault_unlocked(&state, Some(hdr), key);
        }
    });
    card.append(&cont_btn);

    container.append(&outer);
}

fn build_unlock_card(state: &Rc<WindowState>) -> gtk4::Box {
    let (outer, card) = centered_card(crate::window::load_app_icon_widget(48));

    let heading = gtk4::Label::new(Some("Lx Notepad is Locked"));
    heading.add_css_class("title-2");
    card.append(&heading);

    let sub = gtk4::Label::new(Some("Enter your password to unlock your encrypted notes."));
    sub.set_wrap(true);
    sub.set_justify(gtk4::Justification::Center);
    sub.add_css_class("dim-label");
    card.append(&sub);

    let pw_entry = gtk4::PasswordEntry::builder()
        .placeholder_text("Password")
        .show_peek_icon(true)
        .build();
    let rk_entry = gtk4::Entry::builder()
        .placeholder_text("Recovery key (XXXX-XXXX-…)")
        .visible(false)
        .build();
    card.append(&pw_entry);
    card.append(&rk_entry);

    let use_rk_toggle = gtk4::CheckButton::with_label("Unlock with recovery key instead");
    let pw_t = pw_entry.clone();
    let rk_t = rk_entry.clone();
    let sub_t = sub.clone();
    use_rk_toggle.connect_toggled(move |chk| {
        let use_rk = chk.is_active();
        pw_t.set_visible(!use_rk);
        rk_t.set_visible(use_rk);
        if use_rk {
            sub_t.set_text("Enter your one-time recovery key to unlock your notes.");
            rk_t.grab_focus();
        } else {
            sub_t.set_text("Enter your password to unlock your encrypted notes.");
            pw_t.grab_focus();
        }
    });
    card.append(&use_rk_toggle);

    let err_label = gtk4::Label::new(Some(""));
    err_label.add_css_class("error");
    err_label.set_wrap(true);
    err_label.set_visible(false);
    card.append(&err_label);

    let spinner = gtk4::Spinner::new();
    spinner.set_visible(false);

    let unlock_btn = gtk4::Button::builder()
        .label("Unlock")
        .hexpand(true)
        .build();
    unlock_btn.add_css_class("suggested-action");
    unlock_btn.add_css_class("pill");

    let btn_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    btn_row.append(&unlock_btn);
    btn_row.append(&spinner);
    card.append(&btn_row);

    let do_unlock = {
        let s = Rc::downgrade(state);
        let pw = pw_entry.clone();
        let rk = rk_entry.clone();
        let toggle = use_rk_toggle.clone();
        let err = err_label.clone();
        let btn = unlock_btn.clone();
        let spin = spinner.clone();
        Rc::new(move || {
            let Some(state) = s.upgrade() else {
                return;
            };
            let use_rk = toggle.is_active();
            let secret = if use_rk {
                Zeroizing::new(rk.text().to_string())
            } else {
                Zeroizing::new(pw.text().to_string())
            };
            if secret.is_empty() {
                err.set_text(if use_rk {
                    "Enter your recovery key."
                } else {
                    "Enter your password."
                });
                err.set_visible(true);
                return;
            }
            err.set_visible(false);
            btn.set_sensitive(false);
            spin.set_visible(true);
            spin.start();

            let vault_path = state.vault_path();
            let s2 = Rc::downgrade(&state);
            let btn2 = btn.clone();
            let spin2 = spin.clone();
            let err2 = err.clone();
            let pw2 = pw.clone();
            let rk2 = rk.clone();
            glib::spawn_future_local(async move {
                let res = gio::spawn_blocking(move || {
                    let header = VaultHeader::load_from_file(&vault_path)?;
                    let db_key = if use_rk {
                        let parsed = RecoveryKey::parse(&secret)?;
                        header.unlock_with_recovery(&parsed)?
                    } else {
                        header.unlock_with_password(&secret)?
                    };
                    Ok::<_, crate::crypto::CryptoError>((header, db_key))
                })
                .await;

                spin2.stop();
                spin2.set_visible(false);
                btn2.set_sensitive(true);

                match res {
                    Ok(Ok((header, db_key))) => {
                        pw2.set_text("");
                        rk2.set_text("");
                        if let Some(state) = s2.upgrade() {
                            on_vault_unlocked(&state, Some(header), db_key);
                        }
                    }
                    Ok(Err(e)) => {
                        err2.set_text(&e.to_string());
                        err2.set_visible(true);
                    }
                    Err(_) => {
                        err2.set_text("Unlock failed unexpectedly.");
                        err2.set_visible(true);
                    }
                }
            });
        })
    };

    let d1 = do_unlock.clone();
    unlock_btn.connect_clicked(move |_| d1());
    let d2 = do_unlock.clone();
    pw_entry.connect_activate(move |_| d2());
    let d3 = do_unlock;
    rk_entry.connect_activate(move |_| d3());

    glib::idle_add_local_once(move || {
        pw_entry.grab_focus();
    });

    outer
}
