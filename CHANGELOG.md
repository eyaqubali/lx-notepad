# Changelog

All notable changes to **Lx Notepad** (by [Progomon](https://progomon.com), developed by [eyaqubali](https://eyaqubali.com)) are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.5] - 2026-12-26

### Fixed
- Fixed **Save As…**, **Open File…**, and **Backup Export / Restore** not opening outside Flatpak (especially on Snap and Ubuntu 26.04) where `PR_SET_DUMPABLE=0` blocked `xdg-desktop-portal` `/proc/<pid>/root` checks, by switching to in-process `gtk4::FileChooserDialog` (keeping `gtk4::FileDialog` inside Flatpak and keeping `PR_SET_DUMPABLE=0` hardening intact).
- Set `GTK_USE_PORTAL=0` outside Flatpak before GTK starts so native **`Print (Ctrl+P)`** and system dialogs bypass the blocked portal.

### Improved
- Removed automatic underlines from clickable blue links in the editor (links remain blue, show a hand cursor on hover, and open on single click).

## [0.1.4] - 2026-12-26

### Improved
- Replaced the fleeting no-password lock toast with a clear **`No Password Set`** dialog featuring a direct **`Set Password…`** button (opens Settings → Security), and stopped background idle/screen-lock signals from nagging in Auto-Unlock mode.
- Rewrote the **Save As…** export warning in plain, easy-to-read English (**`Save a Plain-Text Copy?`**) while preserving the honest unencrypted-file warning, and added a `"Saved “<filename>”."` confirmation toast.
- Kept the top heading dropdown button at a steady 2 characters (**`NT`**, **`H1`**, **`H2`**, **`H3`**) so the toolbar never shifts when moving between headings and normal text.
- Updated the `.deb` package description to accurately list **58 plain-text formats** and **15 dotfiles**.

### Fixed
- Fixed **Save As…** not opening reliably after confirming the warning dialog by deferring `gtk4::FileDialog::save()` with `glib::idle_add_local_once`.
- **Open** and **Save As** now display real dialog errors instead of silently failing (while still ignoring user Cancel/`Dismissed`).
- **`Edit → Undo`** and **`Edit → Redo`** now dynamically enable/disable based on actual buffer undo/redo history, vault lock state, and read-only mode.

## [0.1.3] - 2026-12-23

### Added
- Expanded plain-text support from **28 to 58 extensions** (+30 new: `.tsx`, `.jsx`, `.mjs`, `.cjs`, `.go`, `.php`, `.rb`, `.swift`, `.lua`, `.zsh`, `.fish`, `.bash`, `.r`, `.scala`, `.gradle`, `.env`, `.cfg`, `.properties`, `.editorconfig`, `.ndjson`, `.graphql`, `.lock`, `.tf`, `.cmake`, `.rst`, `.org`, `.tex`, `.diff`, `.patch`, `.ass`).
- Added **15 extensionless and dotfile names** (`README`, `LICENSE`, `NOTICE`, `CHANGELOG`, `AUTHORS`, `Makefile`, `Dockerfile`, `Containerfile`, `.gitignore`, `.gitattributes`, `.dockerignore`, `.env`, `.bashrc`, `.zshrc`, `.profile`).
- Added smart UTF-8/UTF-16 plain-text fallback for unknown non-binary extensions (with a 50 MiB safety limit and immediate rejection of known binary extensions).
- Redesigned **Settings** as a compact two-pane sidebar dialog (`780×470`) with left category navigation (**Editor**, **Security**, **Backup**, **Default App**) and generous margins so it no longer overlaps the top/bottom window edges.
- Added plain-text **Markdown Formatting Toolbar** right inside the menu bar (`H1 ⌄`, Lists `⌄`, **B**, *I*, Insert Link, Clear Formatting) with live reversible `GtkTextTag` visual styling (big bold headings, bold, italic, strikethrough, inline code pills, blue underlined clickable links via `Ctrl+Click` / `Ctrl+Shift+U`, and read-only protection) while keeping saved files 100% pure plain text and skipping giant files (>100k chars) for instant 10 MB/50 MB pastes.
- Added `removable-media` plug in `snap/snapcraft.yaml` so Snap users can open/save files on USB and external drives (`/media`, `/mnt`).
- Added one-time automatic default-app setup on first launch for everyday notepad, note, doc, diff, and subtitle formats (`.txt`, `.md`, `.log`, `.srt`, `.vtt`, `.ass`, `.rst`, `.org`, `.diff`, `.patch`) plus any supported format with no existing default app — without touching developers' assigned code editors — and fixed **ON/OFF** toggling via `~/.config/mimeapps.list`.

### Fixed
- Case-insensitive Open dialog file filter (now matches both lowercase and uppercase extensions plus dotfiles/extensionless names).
- `Save As…` now preserves extensionless/dotfile plain-text names like `Makefile` and `.gitignore` instead of appending `.txt`.
- Snap strict confinement launch fix (`NON_UNIQUE` inside Snap) to avoid AppArmor D-Bus registration failures while keeping single-instance mode on `.deb`, `.AppImage`, source, and Flatpak.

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
