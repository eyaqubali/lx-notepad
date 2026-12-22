# Lx Notepad Security Design & Threat Model

**Lx Notepad** (by [Progomon](https://progomon.com), developed by [eyaqubali](https://eyaqubali.com)) is an offline, plain-text Linux notes application designed around audited cryptographic primitives and strict local privacy.

## What Lx Notepad Protects

- **Data at rest (database & session state):**
  - The entire SQLite database (`notes.db`), including note contents, tab titles, open-tab order, cursor/scroll positions, tags, pins, read-only flags, trash, settings, unsaved edits to opened disk files, and WAL/journal files, is encrypted with **SQLCipher** (via `rusqlite` `bundled-sqlcipher`).
  - `PRAGMA secure_delete = ON` overwrites deleted records inside encrypted pages.
- **Key management:**
  - On first setup, Lx Notepad generates a random **256-bit database key** using OS entropy (`getrandom`).
  - That database key is wrapped with **XChaCha20-Poly1305** (random 192-bit nonce) under a key derived from your password using **Argon2id v0x13** (64 MiB memory, 3 passes, 1 lane, random 128-bit salt).
  - A separate random **256-bit recovery key** wraps the same database key using its own independent random salt and nonce.
  - Neither the password nor the recovery key is ever stored on disk.
  - **First-run choice — Auto-Unlock vs. Password:** On first open, Lx Notepad lets you explicitly choose between **Skip Password (Auto-Unlock)** or **Use a Password (Lock On)** with plain explanations of both trade-offs. You can switch between them anytime in *Settings → Security*.
  - **Auto-Unlock mode:** Stores a random 256-bit DB key in `auto_key.bin` (`0600`) inside the `0700` data directory (`~/.local/share/lx-notepad/` or `$XDG_DATA_HOME/lx-notepad/`). The database stays SQLCipher-encrypted on disk and opens instantly with zero prompt, **but anyone with access to your Linux user login or home folder can read it**.
  - **Password mode + Session Keyring (optional, recommended for sensitive notes):** Enable a vault password anytime in *Settings → Security*. Unlocking verifies Argon2id (64 MiB, 3 passes) and stores the unlocked key in the RAM-backed **Secret Service `session` collection** (GNOME Keyring, KWallet, KeePassXC, etc.) when available, so closing and reopening during the same Linux login session opens instantly. Pressing `Ctrl+L`, locking the screen, suspending, logging out, or disabling the password clears the session keyring entry immediately. On Linux desktops without a Secret Service daemon, Lx Notepad degrades gracefully and asks for the password on each launch.
- **Encrypted backups (`.ppbackup`):**
  - Backups bundle `vault.bin` and the already-encrypted `notes.db`, then re-encrypt and authenticate the archive under a backup passphrase using **Argon2id** (64 MiB, 3 passes, random salt) and **XChaCha20-Poly1305**.
  - Restoring verifies the Poly1305 authentication tag before replacing live data.
- **Auto-lock & memory clearing:**
  - Manual lock (`Ctrl+L`) and automatic lock on idle, desktop screen lock, and system suspend save pending edits, checkpoint and close the SQLCipher database, zeroize the in-memory database key (`zeroize`), and clear editor buffers and undo histories.
- **Process & privacy hardening:**
  - Attempts `prctl(PR_SET_DUMPABLE, 0)` and `setrlimit(RLIMIT_CORE, 0)` at startup to prevent core dumps and unprivileged `ptrace` attaches.
  - Zero network code, telemetry, analytics, or update checks. (The explicit *Open Link in Browser* action validates `http://`/`https://` URLs and hands them off to the OS default browser via `gio::AppInfo::launch_default_for_uri` only when you click it.)
  - Note text is never written to logs, temporary files, or the desktop recent-files list.
  - Optional automatic clipboard clearing after a configurable delay.

## What Lx Notepad Does NOT Protect Against

Be realistic about the limits of any desktop application:

1. **Malware, keyloggers, or root access on an unlocked computer:** If an attacker controls your running user session or root account while the vault is unlocked, they can read keys, text, or screen contents directly.
2. **Plaintext held in toolkit memory while unlocked:** GTK4, GtkSourceView 5, Pango, GLib, and the allocator manage UI text buffers internally and do **not** guarantee cryptographic zeroization of freed copies of note text in RAM.
3. **Swap space and hibernation:** If your operating system does not use encrypted swap or full-disk encryption, unlocked memory pages may be paged to disk by the kernel.
4. **Clipboard managers & desktop clipboard history:** While Lx Notepad can clear its own clipboard selection after a timeout, third-party clipboard history daemons may copy and retain anything you press `Ctrl+C` on.
5. **Files opened from disk or exported via `Save As…`:** External plain-text files stay unencrypted at their original location. Only unsaved edits held inside Lx Notepad (and encrypted copies created via *Copy into notes*) are protected by SQLCipher.
6. **Weak passwords or lost credentials:** Argon2id slows brute-force guessing, not weak/common passwords. If you lose **both** your password and your recovery key, your encrypted notes cannot be recovered.
7. **Input methods (IMEs) & spell checkers:** External IME daemons or local dictionary tools process typed/checked words outside Lx Notepad's process memory.
8. **Physical observation & screenshots:** Shoulder surfing or screen-recording tools are outside application control.

## Recommendations

- Use full-disk encryption (LUKS) and encrypted swap on Linux.
- Store your one-time recovery key offline (e.g., paper in a safe or an offline password manager).
- Avoid copying highly sensitive secrets if you run a persistent clipboard history manager.
- Use a long, unique passphrase.

## Reporting Vulnerabilities

Lx Notepad has no online services. If you find a security defect in the source code, contact Progomon via https://progomon.com or https://eyaqubali.com.
