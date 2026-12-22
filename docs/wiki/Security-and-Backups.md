# Security & Backups

For the full threat model, see [SECURITY.md](https://github.com/eyaqubali/lx-notepad/blob/main/SECURITY.md) in the main repository.

---

## First-Run Choice: Password vs. Auto-Unlock

On first launch, Lx Notepad lets you explicitly choose between two modes. You can switch anytime in **Settings → Security**.

| Mode | How It Works | Trade-Off |
|---|---|---|
| **Use a Password (Lock On)** | Generates a random 256-bit DB key wrapped with **Argon2id** (64 MiB, 3 passes, random salt) + **XChaCha20-Poly1305** and a one-time recovery key. | Strongest protection. With a Secret Service keyring (`gnome-keyring`, KWallet, KeePassXC), you unlock once per login session; `Ctrl+L`, screen lock, suspend, and logout clear the keyring entry immediately. |
| **Skip Password (Auto-Unlock)** | Keeps `notes.db` SQLCipher-encrypted using a random 256-bit key stored in `auto_key.bin` (`0600`) inside the `0700` data directory. | Opens instantly with zero prompt, **but anyone with access to your Linux login or home folder can read the database**. |

---

## Encryption Architecture

- **Database:** Entire `notes.db` (notes, tab titles, session state, cursor/scroll positions, tags, pins, trash, settings, unsaved disk-file edits, and WAL/journals) is encrypted with **SQLCipher** (`PRAGMA secure_delete = ON`).
- **Key Wrapping:** Password and one-time recovery key independently wrap the 256-bit database key using **Argon2id v0x13** (64 MiB, 3 passes, 1 lane, random 128-bit salt) and **XChaCha20-Poly1305** (random 192-bit nonce). Neither your password nor recovery key is ever stored on disk.
- **Process Hardening:** Sets `prctl(PR_SET_DUMPABLE, 0)` and `setrlimit(RLIMIT_CORE, 0)` at startup, enforces `0700` folders and `0600` files, zeroizes in-memory keys on lock (`zeroize`), and clears editor text/undo history.
- **Zero Network Code:** No telemetry, analytics, cloud sync, or automatic update checks inside the app.
- **Clipboard Auto-Clear:** Optional timeout in Settings clears clipboard selections made by Lx Notepad.

---

## Encrypted Backups (`.ppbackup`)

In **Settings → Backup**, you can create and restore encrypted `.ppbackup` archives:
- Bundles `vault.bin` and the encrypted `notes.db`, then re-encrypts and authenticates the archive with **Argon2id** (64 MiB, 3 passes) + **XChaCha20-Poly1305**.
- Restore verifies the Poly1305 authentication tag before replacing live data.
- Store backups and your **one-time recovery key** in separate safe offline locations.

---

## Honest Limitations (What Is NOT Protected)

No desktop app can protect against everything:

1. Malware, keyloggers, or root access while the vault is unlocked.
2. Plaintext copies held in GTK4 / GtkSourceView 5 / GLib / Pango memory while unlocked.
3. Unencrypted swap space or hibernation images (use OS full-disk encryption / encrypted swap).
4. Third-party clipboard history managers.
5. External disk files or files exported with `Save As…` (they remain unencrypted).
6. Weak passwords, or losing **both** your password and recovery key (data cannot be recovered).
7. External input methods (IMEs) and local spell checkers.
8. Physical observation or screen recording.
