//! Auto-lock watchers for Linux screen lock, suspend/hibernate, idle timeout, and SIGTERM.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use gtk4::{gio, glib};

static SIGTERM_RECEIVED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sigterm(_sig: libc::c_int) {
    SIGTERM_RECEIVED.store(true, Ordering::SeqCst);
}

/// Installs a minimal async-signal-safe SIGTERM handler.
pub fn install_sigterm_handler() {
    unsafe {
        libc::signal(
            libc::SIGTERM,
            handle_sigterm as *const () as libc::sighandler_t,
        );
    }
}

/// Returns `true` once if SIGTERM has been received.
pub fn take_sigterm_flag() -> bool {
    SIGTERM_RECEIVED.swap(false, Ordering::SeqCst)
}

/// Subscribes to D-Bus screen-lock and suspend signals (`logind`, GNOME/freedesktop ScreenSaver).
/// Subscriptions automatically unsubscribe when the returned handles are dropped.
pub fn subscribe_system_lock_signals(on_lock: impl Fn() + 'static) -> Vec<gio::SignalSubscription> {
    let mut subs = Vec::new();
    let cb = Rc::new(on_lock);

    // 1. System bus: systemd-logind PrepareForSleep(true) -> suspend / hibernate.
    if let Ok(sys_bus) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
        let cb1 = cb.clone();
        subs.push(sys_bus.subscribe_to_signal(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |sig| {
                if let Some(sleeping) = sig.parameters.child_value(0).get::<bool>()
                    && sleeping
                {
                    cb1();
                }
            },
        ));

        let cb2 = cb.clone();
        subs.push(sys_bus.subscribe_to_signal(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Session"),
            Some("Lock"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |_| cb2(),
        ));
    }

    // 2. Session bus: GNOME & freedesktop ScreenSaver ActiveChanged(true).
    if let Ok(sess_bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        for iface in ["org.gnome.ScreenSaver", "org.freedesktop.ScreenSaver"] {
            let cb_ss = cb.clone();
            subs.push(sess_bus.subscribe_to_signal(
                Some(iface),
                Some(iface),
                Some("ActiveChanged"),
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |sig| {
                    if let Some(active) = sig.parameters.child_value(0).get::<bool>()
                        && active
                    {
                        cb_ss();
                    }
                },
            ));
        }
    }

    subs
}

/// Starts a lightweight periodic poll checking `SIGTERM` (every 250 ms).
pub fn start_sigterm_watcher(on_terminate: impl Fn() + 'static) -> glib::SourceId {
    glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
        if take_sigterm_flag() {
            on_terminate();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    })
}
