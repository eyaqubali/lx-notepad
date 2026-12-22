//! Best-effort Linux Secret Service (`org.freedesktop.secrets`) session keyring helper.
//!
//! Stores the unlocked 256-bit DB key in the in-memory `session` collection when available
//! (GNOME Keyring, KWallet Secret Service, KeePassXC, etc.), so closing and reopening Lx Notepad
//! during the same Linux login session doesn't re-prompt for the password.
//!
//! Degrades gracefully on Linux systems without a Secret Service daemon — never crashes or blocks.

use std::collections::HashMap;

use gtk4::glib::variant::ObjectPath;
use gtk4::prelude::ToVariant;
use gtk4::{gio, glib};
use zeroize::Zeroizing;

use crate::crypto::DbKey;

const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE_IFACE: &str = "org.freedesktop.Secret.Service";
const COLLECTION_IFACE: &str = "org.freedesktop.Secret.Collection";
const ITEM_IFACE: &str = "org.freedesktop.Secret.Item";
const SESSION_COLLECTION_PATH: &str = "/org/freedesktop/secrets/collection/session";
const CALL_TIMEOUT_MS: i32 = 1500;

const ATTR_APP_KEY: &str = "lx-notepad-app";
const ATTR_APP_VAL: &str = "lx-notepad";
const ATTR_KIND_KEY: &str = "lx-notepad-kind";
const ATTR_KIND_VAL: &str = "session-db-key";

fn session_bus() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()
}

fn open_plain_session(bus: &gio::DBusConnection) -> Option<String> {
    let reply = bus
        .call_sync(
            Some(SERVICE),
            SERVICE_PATH,
            SERVICE_IFACE,
            "OpenSession",
            Some(&("plain", glib::Variant::from("")).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            CALL_TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let session_path: ObjectPath = reply.child_value(1).get()?;
    Some(session_path.to_string())
}

fn search_matching_items(bus: &gio::DBusConnection) -> Vec<String> {
    let mut attrs = HashMap::new();
    attrs.insert(ATTR_APP_KEY, ATTR_APP_VAL);
    attrs.insert(ATTR_KIND_KEY, ATTR_KIND_VAL);

    let Ok(reply) = bus.call_sync(
        Some(SERVICE),
        SERVICE_PATH,
        SERVICE_IFACE,
        "SearchItems",
        Some(&(attrs,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        CALL_TIMEOUT_MS,
        gio::Cancellable::NONE,
    ) else {
        return Vec::new();
    };

    let unlocked: Vec<ObjectPath> = reply.child_value(0).get().unwrap_or_default();
    unlocked.into_iter().map(|p| p.to_string()).collect()
}

fn key_to_hex(key: &DbKey) -> Zeroizing<String> {
    let pragma = key.to_sqlcipher_pragma();
    // Strip leading `x'` and trailing `'` -> 64 raw lowercase hex chars.
    Zeroizing::new(pragma[2..66].to_string())
}

/// Returns `true` if a Secret Service daemon (`gnome-keyring` / `KWallet` etc.) responds.
pub fn is_available() -> bool {
    let Some(bus) = session_bus() else {
        return false;
    };
    open_plain_session(&bus).is_some()
}

/// Stores the unlocked DB key in the RAM-backed Secret Service `session` collection.
/// Returns `true` if successfully stored, or `false` if unavailable.
pub fn store_session_key(key: &DbKey) -> bool {
    let Some(bus) = session_bus() else {
        return false;
    };
    // Replace any existing entry first.
    clear_session_key();
    let Some(session_path_str) = open_plain_session(&bus) else {
        return false;
    };
    let Ok(session_path) = ObjectPath::try_from(session_path_str.as_str()) else {
        return false;
    };

    let mut attrs = HashMap::new();
    attrs.insert(ATTR_APP_KEY, ATTR_APP_VAL);
    attrs.insert(ATTR_KIND_KEY, ATTR_KIND_VAL);

    let mut props: HashMap<&str, glib::Variant> = HashMap::new();
    props.insert(
        "org.freedesktop.Secret.Item.Label",
        "Lx Notepad Session Unlock Key".to_variant(),
    );
    props.insert("org.freedesktop.Secret.Item.Attributes", attrs.to_variant());

    let hex = key_to_hex(key);
    let secret_bytes = Zeroizing::new(hex.as_bytes().to_vec());
    let secret_tuple = (
        session_path,
        Vec::<u8>::new(),
        secret_bytes.as_slice().to_vec(),
        "text/plain",
    );

    // Ensure the session collection exists; fall back silently if not supported by this daemon.
    let res = bus.call_sync(
        Some(SERVICE),
        SESSION_COLLECTION_PATH,
        COLLECTION_IFACE,
        "CreateItem",
        Some(&(props, secret_tuple, true).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        CALL_TIMEOUT_MS,
        gio::Cancellable::NONE,
    );
    res.is_ok()
}

/// Attempts to retrieve the unlocked DB key from the Secret Service `session` collection.
pub fn load_session_key() -> Option<DbKey> {
    let bus = session_bus()?;
    let items = search_matching_items(&bus);
    let first = items.first()?;
    let session_path_str = open_plain_session(&bus)?;
    let session_path = ObjectPath::try_from(session_path_str.as_str()).ok()?;

    let reply = bus
        .call_sync(
            Some(SERVICE),
            first,
            ITEM_IFACE,
            "GetSecret",
            Some(&(session_path,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            CALL_TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .ok()?;

    let secret_struct = reply.child_value(0);
    let bytes: Vec<u8> = secret_struct.child_value(2).get()?;
    let hex = Zeroizing::new(String::from_utf8(bytes).ok()?);
    DbKey::from_hex(&hex).ok()
}

/// Deletes any stored Lx Notepad session unlock key from the Secret Service keyring.
pub fn clear_session_key() {
    let Some(bus) = session_bus() else {
        return;
    };
    for path in search_matching_items(&bus) {
        let _ = bus.call_sync(
            Some(SERVICE),
            &path,
            ITEM_IFACE,
            "Delete",
            None,
            None,
            gio::DBusCallFlags::NONE,
            CALL_TIMEOUT_MS,
            gio::Cancellable::NONE,
        );
    }
}
