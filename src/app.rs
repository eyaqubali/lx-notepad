use std::path::PathBuf;

use adw::prelude::*;
use gtk4::{gdk, gio};
use libadwaita as adw;

use crate::hardening::HardeningStatus;
use crate::window::{self, build_main_window};

pub const APP_ID: &str = "com.progomon.LxNotepad";

const STYLE_CSS: &str = include_str!("style.css");

pub fn run(hardening: HardeningStatus) -> gtk4::glib::ExitCode {
    let mut flags = gio::ApplicationFlags::HANDLES_OPEN;
    if std::env::var_os("SNAP").is_some() {
        // Strict Snap confinement blocks claiming the well-known D-Bus name
        // unless a manually-reviewed dbus slot is granted by the Snap Store.
        // Using NON_UNIQUE inside Snap keeps launching instant while keeping
        // single-instance behavior on .deb, AppImage, source, and Flatpak.
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(flags)
        .build();

    app.connect_startup(|app| {
        load_base_css();

        let quit = gio::SimpleAction::new("quit", None);
        let app_weak = app.downgrade();
        quit.connect_activate(move |_, _| {
            if let Some(app) = app_weak.upgrade() {
                if let Some(win) = app.active_window() {
                    win.close();
                } else {
                    app.quit();
                }
            }
        });
        app.add_action(&quit);
    });

    app.connect_activate(move |app| {
        if let Some(existing) = app.active_window() {
            existing.present();
            return;
        }
        let window = build_main_window(app, hardening, Vec::new());
        window.present();
    });

    // Single-instance file opening (`Exec=lx-notepad %F`).
    app.connect_open(move |app, files, _| {
        let paths: Vec<PathBuf> = files.iter().filter_map(|f| f.path()).collect();
        if let Some(existing) = app.active_window() {
            existing.present();
            window::enqueue_or_open_paths(&paths);
            return;
        }
        let window = build_main_window(app, hardening, paths);
        window.present();
    });

    app.run()
}

fn load_base_css() {
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(STYLE_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
