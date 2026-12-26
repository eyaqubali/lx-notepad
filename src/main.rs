mod app;
mod autolock;
mod crypto;
mod editor_ops;
mod file_actions;
mod file_formats;
mod find_bar;
mod hardening;
mod keyring;
mod link_util;
mod md_format;
mod mime_defaults;
mod notes_dialog;
mod print_op;
mod quick_switcher;
mod search;
mod settings_dialog;
mod shortcuts_dialog;
mod smart_format;
mod spellcheck;
mod storage;
mod tab;
mod tab_context;
mod text_stats;
mod vault_ui;
mod window;

fn main() -> gtk4::glib::ExitCode {
    let hardening_status = hardening::apply_process_hardening();
    // Keep PR_SET_DUMPABLE=0 hardening intact while avoiding xdg-desktop-portal calls
    // that fail on `/proc/<pid>/root` outside Flatpak (native .deb, AppImage, source).
    // Flatpak mounts portals via bubblewrap (`/.flatpak-info`).
    if !std::path::Path::new("/.flatpak-info").exists()
        && std::env::var_os("GTK_USE_PORTAL").is_none()
    {
        unsafe {
            std::env::set_var("GTK_USE_PORTAL", "0");
        }
    }
    autolock::install_sigterm_handler();
    app::run(hardening_status)
}
