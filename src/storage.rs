//! Encrypted SQLCipher storage layer for notes, tags, pins, read-only state,
//! session state, trash, closed tabs, and settings.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::crypto::DbKey;
use crate::file_formats::FileEncoding;
use crate::hardening::tighten_db_permissions;
use crate::search::{NoteSearchHit, extract_note_hits};
use crate::text_stats::LineEnding;

#[derive(Debug, Clone)]
pub struct StoredNote {
    pub id: i64,
    pub custom_title: Option<String>,
    pub content: String,
    pub tags: String,
    pub external_path: Option<PathBuf>,
    pub external_encoding: FileEncoding,
    pub external_eol: LineEnding,
    pub external_hash: Option<u64>,
    pub is_open: bool,
    pub is_pinned: bool,
    pub is_readonly: bool,
    pub cursor_offset: i32,
    pub scroll_y: f64,
    pub is_active: bool,
    pub in_trash: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct SessionTabSnapshot {
    pub note_id: i64,
    pub tab_order: i32,
    pub cursor_offset: i32,
    pub scroll_y: f64,
    pub is_active: bool,
    pub is_pinned: bool,
    pub is_readonly: bool,
}

#[derive(Debug, Clone)]
pub struct ExternalRecordMeta {
    pub path: PathBuf,
    pub encoding: FileEncoding,
    pub line_ending: LineEnding,
    pub hash: u64,
}

pub struct EncryptedStore {
    conn: Connection,
    db_path: PathBuf,
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn eol_to_db(eol: LineEnding) -> &'static str {
    match eol {
        LineEnding::Lf => "lf",
        LineEnding::Crlf => "crlf",
        LineEnding::Mixed => "mixed",
    }
}

fn eol_from_db(s: &str) -> LineEnding {
    match s {
        "crlf" => LineEnding::Crlf,
        "mixed" => LineEnding::Mixed,
        _ => LineEnding::Lf,
    }
}

const NOTE_SELECT: &str =
    "SELECT id, title, content, tags, external_path, external_encoding, external_eol,
            external_hash, is_open, is_pinned, is_readonly, cursor_offset, scroll_y,
            is_active, in_trash, created_at, updated_at
     FROM notes";

impl EncryptedStore {
    /// Opens (or creates) an encrypted SQLCipher database at `db_path` using `key`.
    pub fn open(db_path: &Path, key: &DbKey) -> Result<Self, String> {
        let conn = Connection::open(db_path)
            .map_err(|e| format!("Could not open database: {e}"))?;

        let pragma_key = key.to_sqlcipher_pragma();
        conn.pragma_update(None, "key", pragma_key.as_str())
            .map_err(|e| format!("Could not unlock encrypted database: {e}"))?;
        drop(pragma_key);

        // Verify the database actually decrypts with this key.
        let _: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
            .map_err(|_| "Could not decrypt notes database with this key.".to_string())?;

        // Security & durability pragmas (WAL and journal are also SQLCipher-encrypted).
        let _ = conn.pragma_update(None, "cipher_memory_security", "ON");
        let _ = conn.pragma_update(None, "secure_delete", "ON");
        let _ = conn.pragma_update(None, "foreign_keys", "ON");
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.pragma_update(None, "synchronous", "FULL");

        init_schema(&conn)?;
        tighten_db_permissions(db_path);

        Ok(Self {
            conn,
            db_path: db_path.to_path_buf(),
        })
    }

    pub fn create_note(
        &self,
        content: &str,
        custom_title: Option<&str>,
        tags: &str,
        external: Option<&ExternalRecordMeta>,
    ) -> Result<i64, String> {
        let now = unix_now();
        let (ext_path, ext_enc, ext_eol, ext_hash) = match external {
            Some(e) => (
                Some(e.path.to_string_lossy().to_string()),
                e.encoding.to_db_str(),
                eol_to_db(e.line_ending),
                Some(format!("{:016x}", e.hash)),
            ),
            None => (None, "utf8", "lf", None),
        };
        self.conn
            .execute(
                "INSERT INTO notes
                 (title, content, tags, external_path, external_encoding, external_eol,
                  external_hash, is_open, is_pinned, is_readonly, tab_order, cursor_offset,
                  scroll_y, is_active, in_trash, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 0, 0, 0, 0, 0.0, 0, 0, ?8, ?8)",
                params![custom_title, content, tags, ext_path, ext_enc, ext_eol, ext_hash, now],
            )
            .map_err(|e| format!("Could not create note: {e}"))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_note(
        &self,
        id: i64,
        content: &str,
        custom_title: Option<&str>,
        tags: &str,
        external: Option<&ExternalRecordMeta>,
    ) -> Result<(), String> {
        let now = unix_now();
        let (ext_path, ext_enc, ext_eol, ext_hash) = match external {
            Some(e) => (
                Some(e.path.to_string_lossy().to_string()),
                e.encoding.to_db_str(),
                eol_to_db(e.line_ending),
                Some(format!("{:016x}", e.hash)),
            ),
            None => (None, "utf8", "lf", None),
        };
        self.conn
            .execute(
                "UPDATE notes
                 SET title = ?2, content = ?3, tags = ?4, external_path = ?5,
                     external_encoding = ?6, external_eol = ?7, external_hash = ?8,
                     updated_at = ?9
                 WHERE id = ?1",
                params![
                    id,
                    custom_title,
                    content,
                    tags,
                    ext_path,
                    ext_enc,
                    ext_eol,
                    ext_hash,
                    now
                ],
            )
            .map_err(|e| format!("Could not save note: {e}"))?;
        Ok(())
    }

    pub fn update_note_tags(&self, id: i64, tags: &str) -> Result<(), String> {
        let now = unix_now();
        self.conn
            .execute(
                "UPDATE notes SET tags = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, tags.trim(), now],
            )
            .map_err(|e| format!("Could not update tags: {e}"))?;
        Ok(())
    }

    pub fn get_note(&self, id: i64) -> Result<Option<StoredNote>, String> {
        let sql = format!("{NOTE_SELECT} WHERE id = ?1");
        self.conn
            .query_row(&sql, params![id], row_to_note)
            .optional()
            .map_err(|e| format!("Could not load note: {e}"))
    }

    pub fn list_open_notes(&self) -> Result<Vec<StoredNote>, String> {
        self.query_notes(&format!(
            "{NOTE_SELECT} WHERE is_open = 1 AND in_trash = 0
             ORDER BY is_pinned DESC, tab_order ASC, id ASC"
        ))
    }

    pub fn list_all_notes(&self) -> Result<Vec<StoredNote>, String> {
        self.query_notes(&format!(
            "{NOTE_SELECT} WHERE in_trash = 0 ORDER BY updated_at DESC, id DESC"
        ))
    }

    pub fn list_trash_notes(&self) -> Result<Vec<StoredNote>, String> {
        self.query_notes(&format!(
            "{NOTE_SELECT} WHERE in_trash = 1 ORDER BY trashed_at DESC, id DESC"
        ))
    }

    fn query_notes(&self, sql: &str) -> Result<Vec<StoredNote>, String> {
        let mut stmt = self
            .conn
            .prepare(sql)
            .map_err(|e| format!("Could not prepare note query: {e}"))?;
        let rows = stmt
            .query_map([], row_to_note)
            .map_err(|e| format!("Could not query notes: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("Could not read note row: {e}"))?);
        }
        Ok(out)
    }

    /// Saves open tab ordering, active tab, pin/read-only state, cursor offset, and vertical scroll.
    pub fn save_session(&self, tabs: &[SessionTabSnapshot]) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("Could not start session transaction: {e}"))?;
        tx.execute("UPDATE notes SET is_open = 0, is_active = 0 WHERE is_open = 1", [])
            .map_err(|e| format!("Could not reset open tabs: {e}"))?;
        for t in tabs {
            tx.execute(
                "UPDATE notes
                 SET is_open = 1, tab_order = ?2, cursor_offset = ?3,
                     scroll_y = ?4, is_active = ?5, is_pinned = ?6, is_readonly = ?7
                 WHERE id = ?1 AND in_trash = 0",
                params![
                    t.note_id,
                    t.tab_order,
                    t.cursor_offset,
                    t.scroll_y,
                    i32::from(t.is_active),
                    i32::from(t.is_pinned),
                    i32::from(t.is_readonly),
                ],
            )
            .map_err(|e| format!("Could not update session tab: {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("Could not commit session state: {e}"))?;
        Ok(())
    }

    pub fn mark_tab_closed(&self, note_id: i64) -> Result<(), String> {
        let now = unix_now();
        self.conn
            .execute(
                "UPDATE notes SET is_open = 0, is_active = 0, is_pinned = 0 WHERE id = ?1",
                params![note_id],
            )
            .map_err(|e| format!("Could not close note tab: {e}"))?;
        self.conn
            .execute(
                "INSERT INTO closed_tabs (note_id, closed_at) VALUES (?1, ?2)",
                params![note_id, now],
            )
            .map_err(|e| format!("Could not record closed tab: {e}"))?;
        let _ = self.conn.execute(
            "DELETE FROM closed_tabs WHERE id NOT IN (
                 SELECT id FROM closed_tabs ORDER BY id DESC LIMIT 50
             )",
            [],
        );
        Ok(())
    }

    pub fn mark_tab_open(&self, note_id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE notes SET is_open = 1, in_trash = 0, trashed_at = NULL WHERE id = ?1",
                params![note_id],
            )
            .map_err(|e| format!("Could not reopen note: {e}"))?;
        Ok(())
    }

    pub fn pop_last_closed_note(&self) -> Result<Option<i64>, String> {
        loop {
            let entry: Option<(i64, i64)> = self
                .conn
                .query_row(
                    "SELECT id, note_id FROM closed_tabs ORDER BY id DESC LIMIT 1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| format!("Could not read closed tabs: {e}"))?;
            let Some((entry_id, note_id)) = entry else {
                return Ok(None);
            };
            let _ = self
                .conn
                .execute("DELETE FROM closed_tabs WHERE id = ?1", params![entry_id]);
            if let Some(note) = self.get_note(note_id)?
                && !note.in_trash
            {
                self.mark_tab_open(note_id)?;
                return Ok(Some(note_id));
            }
        }
    }

    pub fn move_to_trash(&self, note_id: i64) -> Result<(), String> {
        let now = unix_now();
        self.conn
            .execute(
                "UPDATE notes SET in_trash = 1, is_open = 0, is_active = 0, is_pinned = 0, trashed_at = ?2 WHERE id = ?1",
                params![note_id, now],
            )
            .map_err(|e| format!("Could not move note to Trash: {e}"))?;
        Ok(())
    }

    pub fn restore_from_trash(&self, note_id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE notes SET in_trash = 0, trashed_at = NULL WHERE id = ?1",
                params![note_id],
            )
            .map_err(|e| format!("Could not restore note: {e}"))?;
        Ok(())
    }

    pub fn delete_permanently(&self, note_id: i64) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM notes WHERE id = ?1", params![note_id])
            .map_err(|e| format!("Could not delete note permanently: {e}"))?;
        Ok(())
    }

    pub fn search_all_notes(
        &self,
        query: &str,
        case_sensitive: bool,
        max_total_hits: usize,
    ) -> Result<Vec<NoteSearchHit>, String> {
        let notes = self.list_all_notes()?;
        let mut results = Vec::new();
        for note in notes {
            let display_title = note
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
                .unwrap_or_else(|| crate::text_stats::title_from_content(&note.content));
            let remaining = max_total_hits.saturating_sub(results.len());
            if remaining == 0 {
                break;
            }
            results.extend(extract_note_hits(
                note.id,
                &display_title,
                &note.content,
                query,
                case_sensitive,
                remaining.min(10),
            ));
        }
        Ok(results)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Could not read setting: {e}"))
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| format!("Could not write setting: {e}"))?;
        Ok(())
    }

    pub fn checkpoint(&self) {
        let _ = self
            .conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        tighten_db_permissions(&self.db_path);
    }

    pub fn checkpoint_and_close(self) {
        self.checkpoint();
        let path = self.db_path;
        let _ = self.conn.close();
        tighten_db_permissions(&path);
    }
}

fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS notes (
             id                INTEGER PRIMARY KEY AUTOINCREMENT,
             title             TEXT,
             content           TEXT NOT NULL DEFAULT '',
             tags              TEXT NOT NULL DEFAULT '',
             external_path     TEXT,
             external_bom      INTEGER NOT NULL DEFAULT 0,
             external_encoding TEXT NOT NULL DEFAULT 'utf8',
             external_eol      TEXT NOT NULL DEFAULT 'lf',
             external_hash     TEXT,
             is_open           INTEGER NOT NULL DEFAULT 1,
             is_pinned         INTEGER NOT NULL DEFAULT 0,
             is_readonly       INTEGER NOT NULL DEFAULT 0,
             tab_order         INTEGER NOT NULL DEFAULT 0,
             cursor_offset     INTEGER NOT NULL DEFAULT 0,
             scroll_y          REAL NOT NULL DEFAULT 0.0,
             is_active         INTEGER NOT NULL DEFAULT 0,
             in_trash          INTEGER NOT NULL DEFAULT 0,
             created_at        INTEGER NOT NULL,
             updated_at        INTEGER NOT NULL,
             trashed_at        INTEGER
         );
         CREATE TABLE IF NOT EXISTS closed_tabs (
             id        INTEGER PRIMARY KEY AUTOINCREMENT,
             note_id   INTEGER NOT NULL,
             closed_at INTEGER NOT NULL,
             FOREIGN KEY(note_id) REFERENCES notes(id) ON DELETE CASCADE
         );
         CREATE TABLE IF NOT EXISTS settings (
             key   TEXT PRIMARY KEY,
             value TEXT NOT NULL
         );",
    )
    .map_err(|e| format!("Could not initialize database schema: {e}"))?;

    // Idempotent column migrations for databases created by earlier builds.
    for alter in [
        "ALTER TABLE notes ADD COLUMN tags TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE notes ADD COLUMN external_encoding TEXT NOT NULL DEFAULT 'utf8'",
        "ALTER TABLE notes ADD COLUMN is_pinned INTEGER NOT NULL DEFAULT 0",
        "ALTER TABLE notes ADD COLUMN is_readonly INTEGER NOT NULL DEFAULT 0",
    ] {
        let _ = conn.execute(alter, []);
    }
    Ok(())
}

fn row_to_note(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredNote> {
    let ext_path: Option<String> = r.get(4)?;
    let ext_enc: String = r.get(5)?;
    let ext_eol: String = r.get(6)?;
    let ext_hash: Option<String> = r.get(7)?;
    let parsed_hash = ext_hash.and_then(|h| u64::from_str_radix(&h, 16).ok());

    Ok(StoredNote {
        id: r.get(0)?,
        custom_title: r.get(1)?,
        content: r.get(2)?,
        tags: r.get(3)?,
        external_path: ext_path.map(PathBuf::from),
        external_encoding: FileEncoding::from_db_str(&ext_enc),
        external_eol: eol_from_db(&ext_eol),
        external_hash: parsed_hash,
        is_open: r.get::<_, i32>(8)? != 0,
        is_pinned: r.get::<_, i32>(9)? != 0,
        is_readonly: r.get::<_, i32>(10)? != 0,
        cursor_offset: r.get(11)?,
        scroll_y: r.get(12)?,
        is_active: r.get::<_, i32>(13)? != 0,
        in_trash: r.get::<_, i32>(14)? != 0,
        created_at: r.get(15)?,
        updated_at: r.get(16)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn sqlcipher_encrypts_file_and_rejects_wrong_key() {
        let dir = std::env::temp_dir().join(format!("lx_notepad_db_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("notes.db");

        let key1 = DbKey::generate().unwrap();
        let key2 = DbKey::generate().unwrap();

        let store = EncryptedStore::open(&db_path, &key1).unwrap();
        let id = store
            .create_note("SUPER_SECRET_MARKER আমি বাংলা", Some("Secret Title"), "work,private", None)
            .unwrap();
        store.set_setting("theme", "dark").unwrap();
        store.checkpoint_and_close();

        let raw = fs::read(&db_path).unwrap();
        assert!(!raw.windows(19).any(|w| w == b"SUPER_SECRET_MARKER"));
        assert!(!raw.windows(12).any(|w| w == b"Secret Title"));

        assert!(EncryptedStore::open(&db_path, &key2).is_err());

        let reopened = EncryptedStore::open(&db_path, &key1).unwrap();
        let note = reopened.get_note(id).unwrap().unwrap();
        assert_eq!(note.custom_title.as_deref(), Some("Secret Title"));
        assert_eq!(note.tags, "work,private");
        assert_eq!(note.content, "SUPER_SECRET_MARKER আমি বাংলা");
        assert_eq!(reopened.get_setting("theme").unwrap().as_deref(), Some("dark"));
        reopened.checkpoint_and_close();

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_pins_readonly_closed_tabs_trash_and_search() {
        let dir = std::env::temp_dir().join(format!("lx_notepad_db_sess_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("notes.db");

        let key = DbKey::generate().unwrap();
        let store = EncryptedStore::open(&db_path, &key).unwrap();
        let id1 = store.create_note("alpha note\nneedle line", None, "alpha", None).unwrap();
        let id2 = store.create_note("beta note", Some("Beta"), "pinned", None).unwrap();

        store
            .save_session(&[
                SessionTabSnapshot {
                    note_id: id2,
                    tab_order: 0,
                    cursor_offset: 4,
                    scroll_y: 120.5,
                    is_active: true,
                    is_pinned: true,
                    is_readonly: true,
                },
                SessionTabSnapshot {
                    note_id: id1,
                    tab_order: 1,
                    cursor_offset: 0,
                    scroll_y: 0.0,
                    is_active: false,
                    is_pinned: false,
                    is_readonly: false,
                },
            ])
            .unwrap();

        let open = store.list_open_notes().unwrap();
        assert_eq!(open.len(), 2);
        assert_eq!(open[0].id, id2);
        assert!(open[0].is_active && open[0].is_pinned && open[0].is_readonly);
        assert_eq!(open[0].cursor_offset, 4);
        assert!((open[0].scroll_y - 120.5).abs() < f64::EPSILON);

        store.mark_tab_closed(id2).unwrap();
        assert_eq!(store.list_open_notes().unwrap().len(), 1);
        assert_eq!(store.pop_last_closed_note().unwrap(), Some(id2));
        assert_eq!(store.list_open_notes().unwrap().len(), 2);

        let hits = store.search_all_notes("needle", false, 20).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].note_id, id1);
        assert_eq!(hits[0].line_number, 2);

        store.move_to_trash(id1).unwrap();
        assert_eq!(store.list_trash_notes().unwrap().len(), 1);
        store.restore_from_trash(id1).unwrap();
        store.delete_permanently(id1).unwrap();
        assert!(store.get_note(id1).unwrap().is_none());

        store.checkpoint_and_close();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn crash_durability_wal_recovery_without_checkpoint() {
        let dir = std::env::temp_dir().join(format!("lx_notepad_wal_crash_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("notes.db");
        let key = DbKey::generate().unwrap();

        let id = {
            let store = EncryptedStore::open(&db_path, &key).unwrap();
            let id = store
                .create_note("Initial draft", Some("Crash Test"), "wal", None)
                .unwrap();
            // Simulate ungraceful crash: drop Connection WITHOUT calling checkpoint_and_close().
            store
                .update_note(id, "Committed just before simulated crash!", Some("Crash Test"), "wal", None)
                .unwrap();
            id
        };

        // Reopening must recover committed WAL data cleanly!
        let recovered = EncryptedStore::open(&db_path, &key).unwrap();
        let note = recovered.get_note(id).unwrap().unwrap();
        assert_eq!(note.content, "Committed just before simulated crash!");
        assert_eq!(note.tags, "wal");
        recovered.checkpoint_and_close();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn large_10mb_sqlcipher_write_and_read() {
        let dir = std::env::temp_dir().join(format!("lx_notepad_10mb_db_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("notes.db");
        let key = DbKey::generate().unwrap();

        let payload = "Encrypted large note line 1234567890.\n".repeat(290_000); // ~10.7 MB
        assert!(payload.len() >= 10 * 1024 * 1024);

        let store = EncryptedStore::open(&db_path, &key).unwrap();
        let t0 = std::time::Instant::now();
        let id = store.create_note(&payload, Some("10MB Note"), "", None).unwrap();
        let write_ms = t0.elapsed();
        store.checkpoint_and_close();

        let store2 = EncryptedStore::open(&db_path, &key).unwrap();
        let t1 = std::time::Instant::now();
        let loaded = store2.get_note(id).unwrap().unwrap();
        let read_ms = t1.elapsed();
        assert_eq!(loaded.content.len(), payload.len());
        println!("10 MB SQLCipher write: {:?}, read: {:?}", write_ms, read_ms);
        store2.checkpoint_and_close();
        let _ = fs::remove_dir_all(&dir);
    }
}
