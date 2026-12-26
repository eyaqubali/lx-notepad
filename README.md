<div align="center">
  <img src="data/icons/com.progomon.LxNotepad.png" width="96" alt="Lx Notepad icon" />
  <h1>Lx Notepad for Any Linux User</h1>
  <p><strong>A fast, lightweight, encrypted offline plain-text notes app &amp; notepad for Linux.</strong></p>
  <p>
    Built by <strong><a href="https://progomon.com">Progomon</a></strong> · Developed by <strong><a href="https://eyaqubali.com">eyaqubali</a></strong><br/>
    Rust · GTK4 · libadwaita · GtkSourceView 5 · SQLCipher<br/>
    No telemetry. No cloud. No ads. <strong>1.5 MB</strong> <code>.deb</code> installer.
  </p>
  <p>
    <a href="#install"><strong>Install</strong></a> ·
    <a href="#features"><strong>Features</strong></a> ·
    <a href="#keyboard-shortcuts"><strong>Shortcuts</strong></a> ·
    <a href="SECURITY.md"><strong>Security</strong></a> ·
    <a href="https://progomon.com"><strong>progomon.com</strong></a> ·
    <a href="https://eyaqubali.com"><strong>eyaqubali.com</strong></a>
  </p>
  <p>
    <a href="https://snapcraft.io/lx-notepad">
      <img alt="Get it from the Snap Store" src="https://snapcraft.io/en/light/install.svg" />
    </a>
  </p>
</div>

---

## Why Lx Notepad?

**Lx Notepad** (by [Progomon](https://progomon.com)) brings the clean, instant feel of a classic desktop notepad to Ubuntu, Debian, Fedora, Arch, and any modern Linux desktop — with strong local encryption, tabbed editing, smart plain-text lists, and full Unicode support baked in.

### Features

- **Clean, distraction-free UI:** Flat Light, Dark, and System themes with borderless lifted tabs, thin dividers, and a slim rounded scrollbar.
- **Password Lock or Instant Auto-Unlock:** On first launch you clearly choose between:
  - **Use a Password (Lock On)** — Random 256-bit DB key wrapped with **Argon2id** (64 MiB, 3 passes) + **XChaCha20-Poly1305** and a one-time recovery key. With Secret Service (`gnome-keyring` / `KWallet` / `KeePassXC`), you unlock once per Linux login session; quick close &amp; reopen won't ask again. Locks immediately on `Ctrl+L`, screen lock, suspend, or logout.
  - **Skip Password (Auto-Unlock)** — Opens instantly every time with zero prompt. Notes stay SQLCipher-encrypted on disk using a `0600` local key file (trade-offs honestly documented in [SECURITY.md](SECURITY.md)).
  - Switch between modes anytime in **Settings → Security**.
- **Privacy &amp; security first:** Zero network code, zero telemetry, zero analytics, zero update checks, no note text in logs, temp files, or recent-files lists. Process dumping &amp; core dumps disabled (`PR_SET_DUMPABLE`, `RLIMIT_CORE`), `0700` folder / `0600` file permissions.
- **Built for daily writing &amp; power users:**
  - Unlimited draggable tabs with **smooth floating drag preview &amp; left/right drop indicator** (holding a single tab moves the window).
  - **Pin tabs**, **duplicate tab**, **read-only lock**, **tags**, created &amp; modified timestamps, **reopen closed tab** (`Ctrl+Shift+T`), **All Notes &amp; Trash** (`Ctrl+Shift+O`, confirm only on permanent delete), and **Focus / Zen mode** (`Ctrl+Shift+J`, exit via `Esc` or the corner pill button).
  - **Smart plain-text lists:** bullet (`• `), numbered (`1. `), checklists (`- [ ] ` / `- [x] `), auto-continue on `Enter`, exit on empty marker, nested renumbering, `Tab`/`Shift+Tab` indent/outdent, duplicate/move lines, sort, trim spaces, remove blank lines, case conversion.
  - **Search &amp; navigate:** inline Find &amp; Replace (`Ctrl+F` / `Ctrl+H`) with case-sensitive, whole-word, and **PCRE2 regex** (`.*`), Search All Notes (`Ctrl+Shift+F`), Quick Note Switcher (`Ctrl+K`), Go to Line (`Ctrl+G`).
  - **Unicode &amp; large files:** accurate Bengali, Arabic (RTL), and emoji grapheme/word counts computed off-thread. Benchmarked with **10 MB** (`146 ms` stats, `104 ms` encrypted write) and **50 MB** (`718 ms` stats).
  - **Open Link in Browser:** select any `http://` or `https://` URL (or place cursor on it) and press `Ctrl+Shift+U` or click **Edit → Open Link in Browser**. Lx Notepad never makes network requests itself; it only hands off the URL to your default browser when you ask.
  - **Editor options:** font picker, zoom (`50%–300%`), tab width (`2`/`4`/`8`), spaces vs. tabs, show whitespace/line endings, auto-pair brackets &amp; quotes, local-only spell check (`hunspell`/`aspell`), detailed text stats popover, native printing (`Ctrl+P`).
  - **58 plain-text formats + 15 dotfiles/extensionless files:**
    - Text: `.txt`, `.md`, `.log`
    - Data &amp; settings: `.csv`, `.tsv`, `.json`, `.ndjson`, `.xml`, `.yaml`, `.yml`, `.toml`, `.ini`, `.conf`, `.cfg`, `.properties`, `.env`, `.editorconfig`, `.graphql`, `.lock`, `.tf`, `.cmake`
    - Code &amp; scripts: `.sh`, `.bash`, `.zsh`, `.fish`, `.py`, `.js`, `.mjs`, `.cjs`, `.jsx`, `.ts`, `.tsx`, `.html`, `.css`, `.rs`, `.go`, `.php`, `.rb`, `.swift`, `.lua`, `.r`, `.scala`, `.dart`, `.kt`, `.java`, `.c`, `.cpp`, `.h`, `.sql`, `.gradle`
    - Docs, diffs &amp; subtitles: `.rst`, `.org`, `.tex`, `.diff`, `.patch`, `.srt`, `.vtt`, `.ass`
    - Extensionless &amp; dotfiles: `README`, `LICENSE`, `NOTICE`, `CHANGELOG`, `AUTHORS`, `Makefile`, `Dockerfile`, `Containerfile`, `.gitignore`, `.gitattributes`, `.dockerignore`, `.env`, `.bashrc`, `.zshrc`, `.profile`
    - Plus a **smart UTF-8/UTF-16 plain-text fallback** for unknown non-binary extensions (up to 50 MiB). Known binary formats (`.docx`, `.pdf`, images, archives, audio/video, executables, databases) show a friendly unsupported message.
  - Preserves **UTF-8**, **UTF-8 BOM**, **UTF-16 LE/BE**, and legacy **Windows-1252** encodings and **LF / CRLF** line endings.
  - Opened disk files show a clear `DISK` badge and `File · unencrypted` label, store unsaved edits inside the encrypted vault until `Ctrl+S`, warn on external disk changes, and offer **Copy into Notes (Encrypted)**.
  - Single-instance desktop integration (`Exec=lx-notepad %F`) with **smart one-time defaults** on first launch for everyday notepad, doc, diff, subtitle, and unassigned formats (leaves developers' assigned code/browser editors untouched) plus opt-in **ON/OFF** toggles in Settings for all 58 formats verified against Ubuntu `shared-mime-info`.
  - **Encrypted backup &amp; restore** (`.ppbackup` authenticated with Argon2id + XChaCha20-Poly1305).
  - Works smoothly across Linux desktops — degrades gracefully if `gnome-keyring`, `hunspell`, or `xdg-utils` are not installed.

---

## Install

### Snap Store (Ubuntu App Center)
[![Get it from the Snap Store](https://snapcraft.io/en/light/install.svg)](https://snapcraft.io/lx-notepad)

```bash
sudo snap install lx-notepad
```

### One-command install & update (Ubuntu / Debian)
Installs or updates to the latest **Lx Notepad** release directly from GitHub Releases and verifies the **SHA-256 checksum** automatically:

```bash
curl -fsSL https://raw.githubusercontent.com/eyaqubali/lx-notepad/main/scripts/install.sh | bash
```

### Download `.deb` or `.AppImage` manually
Download from **[GitHub Releases (Latest)](https://github.com/eyaqubali/lx-notepad/releases/latest)**:

- **Ubuntu / Debian (`.deb` — 1.5 MB):**
  ```bash
  sudo apt install ./lx-notepad_0.1.5_amd64.deb
  ```
- **Portable `.AppImage`:**
  ```bash
  chmod +x LxNotepad-*-x86_64.AppImage
  ./LxNotepad-*-x86_64.AppImage
  ```

APT automatically installs the required system libraries (`libgtk-4-1`, `libadwaita-1-0`, `libgtksourceview-5-0`, `libssl3t64 | libssl3`, `libc6`). No manual dependency setup needed.

*Optional recommended packages (app works cleanly without them):* `gnome-keyring` (session unlock), `hunspell` (local spell check), `xdg-utils` (Default App settings).

*Compatibility note:* Prebuilt `.deb` targets `amd64` with GTK 4.16+ / libadwaita 1.6+ / GtkSourceView 5.12+ (Ubuntu 24.04/26.04+, Debian 13+, Fedora 41+, Arch Linux).

### Build from source (Any Linux Distribution)

**1. Install build dependencies**

- **Ubuntu / Debian:**
  ```bash
  sudo apt install rustc cargo build-essential pkg-config \
    libgtk-4-dev libadwaita-1-dev libgtksourceview-5-dev libssl-dev
  ```
- **Fedora:**
  ```bash
  sudo dnf install rust cargo gcc pkgconf-pkg-config \
    gtk4-devel libadwaita-devel gtksourceview5-devel openssl-devel
  ```
- **Arch Linux:**
  ```bash
  sudo pacman -S rust base-devel pkgconf gtk4 libadwaita gtksourceview5 openssl
  ```

**2. Build, test, and run**
```bash
cargo test --release
cargo build --release
./target/release/lx-notepad
```

**3. Build packages (`.deb` / `.AppImage`)**
```bash
# Ubuntu / Debian .deb (~1.5 MB)
./scripts/build-deb.sh

# Portable AppImage (requires appimagetool in PATH)
./scripts/build-appimage.sh
```

---

## Keyboard Shortcuts

Press **`F1`** inside Lx Notepad anytime for a searchable shortcuts window.

| Action | Shortcut |
|---|---|
| New tab / Close tab | `Ctrl+N` / `Ctrl+W` |
| Reopen closed tab | `Ctrl+Shift+T` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` · `Ctrl+Alt+Right` / `Ctrl+Alt+Left` · `Ctrl+PageDown` / `Ctrl+PageUp` |
| Quick note switcher | `Ctrl+K` |
| All notes &amp; Trash | `Ctrl+Shift+O` |
| Open file / Save disk file / Save As | `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Y` or `Ctrl+Shift+Z` |
| Find / Replace / Next / Prev | `Ctrl+F` / `Ctrl+H` / `F3` / `Shift+F3` |
| Search all notes / Go to line | `Ctrl+Shift+F` / `Ctrl+G` |
| Open link in browser | `Ctrl+Shift+U` |
| Bullet / Numbered / Checklist / Done | `Ctrl+Alt+B` / `Ctrl+Alt+N` / `Ctrl+Alt+C` / `Ctrl+Enter` |
| Duplicate line / Move line | `Ctrl+D` / `Alt+Up`, `Alt+Down` |
| Zoom in / out / reset | `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` |
| Insert date and time | `F5` |
| Focus / Zen mode | `Ctrl+Shift+J` (`Esc` to exit) |
| Full screen / Lock / Print / Settings | `F11` / `Ctrl+L` / `Ctrl+P` / `Ctrl+,` |
| Keyboard shortcuts help | `F1` |

---

## Security &amp; Privacy

Read [SECURITY.md](SECURITY.md) for the complete cryptographic design and honest list of what Lx Notepad does **not** protect against (malware/root on an unlocked PC, clipboard managers, swap/hibernation, toolkit memory while unlocked, unencrypted disk files, weak passwords).

> **Tip:** Launching Lx Notepad from a terminal may print a harmless `xdg-desktop-portal` warning (`Unable to open /proc/<pid>/root`). This is expected because Lx Notepad intentionally sets `prctl(PR_SET_DUMPABLE, 0)` to block unprivileged process memory dumping and core dumps.

---

## About

- **App Name:** Lx Notepad
- **Company:** [Progomon](https://progomon.com)
- **Developer:** [eyaqubali](https://eyaqubali.com)
- **License:** [MIT](LICENSE)
