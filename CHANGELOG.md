# Changelog

All notable changes to **Lx Notepad** (by [Progomon](https://progomon.com), developed by [eyaqubali](https://eyaqubali.com)) are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.2] - 2026-12-23

### Added
- Snap Store build workflow (`.github/workflows/snap.yml`) with GNOME SDK `LD_LIBRARY_PATH` fix.
- Flathub manifest updated to GNOME 50 runtime with `gtksourceview` `5.18.0`, square `512×512` icon, and pinned Light/Dark screenshots.

## [0.1.1] - 2026-12-23

### Added
- Portable `.AppImage` package built automatically alongside `.deb` in GitHub Actions releases.
- One-command SHA-256-verified installer & updater script (`scripts/install.sh`).

### Changed
- Rewrote `README.md` installation section with one-command install and direct GitHub Releases links.

## [0.1.0] - 2026-12-23

### Added
- **Desktop UI:** Flat Light, Dark, and System themes; borderless lifted tabs with smooth floating drag preview and left/right drop indicators; slim rounded scrollbar; single-tab hold-to-drag window move.
- **Security & Encryption:** Bundled SQLCipher database (`0600` files in `0700` dir); first-run choice between **Use a Password (Lock On)** (Argon2id 64 MiB/3 passes + XChaCha20-Poly1305 + one-time recovery key) and **Skip Password (Auto-Unlock)**; optional Secret Service session keyring unlock (`gnome-keyring` / `KWallet` / `KeePassXC`) with graceful fallback; auto-lock on idle, screen lock, and suspend; `PR_SET_DUMPABLE` and `RLIMIT_CORE` hardening; clipboard auto-clear timer; encrypted `.ppbackup` export/restore.
- **Notes & Session:** Autosave (500 ms idle, max 2 s continuous typing, on close/lock/`SIGTERM`), full session restore (tab order, cursor, scroll), reopen closed tab (`Ctrl+Shift+T`), pin tabs, duplicate tab, read-only lock, tags, created/modified timestamps, All Notes & Trash (`Ctrl+Shift+O`, confirm only on permanent delete), Focus/Zen mode (`Ctrl+Shift+J`, exit via `Esc` or floating pill button).
- **Smart Lists & Formatting:** Bullet (`• `), numbered (`1. `), checklist (`- [ ] ` / `- [x] `), smart `Enter` continuation/exit, nested renumbering, `Tab`/`Shift+Tab` indent/outdent, duplicate/move lines, sort, trim trailing spaces, remove blank lines, case conversion, inline auto-pair brackets/quotes.
- **Search & Navigation:** Find & Replace (`Ctrl+F` / `Ctrl+H`) with case-sensitive, whole-word, and PCRE2 regex (`.*`); Search All Notes (`Ctrl+Shift+F`); Quick Note Switcher (`Ctrl+K`); Go to Line (`Ctrl+G`); arrow-key tab switching (`Ctrl+Alt+Left/Right`); searchable Keyboard Shortcuts dialog (`F1`).
- **File Formats & Desktop Integration:** 28 plain-text formats with UTF-8, UTF-8 BOM, UTF-16 LE/BE, and Windows-1252 detection/preservation; LF/CRLF toggle; `DISK` badge and unencrypted warning on `Save As…`; external-change detection; *Copy into Notes (Encrypted)*; single-instance `Exec=lx-notepad %F`; verified `.desktop` MIME associations and opt-in Default App settings; local-only spell check (`hunspell`/`aspell`); native printing (`Ctrl+P`); explicit *Open Link in Browser* (`Ctrl+Shift+U`).
- **Performance & Packaging:** Off-thread Unicode word/grapheme counts (Bengali, Arabic, emoji); tested on 10 MB & 50 MB text and WAL crash recovery; 1.5 MB `.deb` installer script (`scripts/build-deb.sh`) and portable AppImage script (`scripts/build-appimage.sh`).
