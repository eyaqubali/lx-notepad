# Installation

Lx Notepad can be installed via **Ubuntu App Center (Snap)**, a **one-command installer**, **`.deb`**, portable **`.AppImage`**, or **built from source**.

---

## 1. Snap Store (Ubuntu App Center)

Install straight from **Ubuntu App Center** by searching **`Lx Notepad`**, or run:

```bash
sudo snap install lx-notepad
```

> **Note:** Snap updates automatically in the background via `snapd`. The Snap package uses strict confinement (`core24`, GNOME runtime) and stores its data under `~/snap/lx-notepad/current/`.

---

## 2. One-Command Install & Update (Ubuntu / Debian)

Downloads the latest `.deb` from [GitHub Releases](https://github.com/eyaqubali/lx-notepad/releases/latest) and verifies its **SHA-256 checksum** automatically:

```bash
curl -fsSL https://raw.githubusercontent.com/eyaqubali/lx-notepad/main/scripts/install.sh | bash
```

---

## 3. Manual `.deb` or `.AppImage`

Download from **[GitHub Releases (Latest)](https://github.com/eyaqubali/lx-notepad/releases/latest)**:

### Ubuntu / Debian (`.deb` — ~1.5 MB)
```bash
sudo apt install ./lx-notepad_*_amd64.deb
```

APT automatically resolves all required system libraries (`libgtk-4-1`, `libadwaita-1-0`, `libgtksourceview-5-0`, `libssl3t64 | libssl3`, `libc6`).

### Portable `.AppImage` (Any x86_64 Linux)
```bash
chmod +x LxNotepad-*-x86_64.AppImage
./LxNotepad-*-x86_64.AppImage
```

### Optional Recommended Packages
Lx Notepad works cleanly without these, and enables extra features when present:
- `gnome-keyring` (or KWallet / KeePassXC) — unlocks once per login session in Password mode
- `hunspell` (or `aspell`) — local-only offline spell checking
- `xdg-utils` — Default App file-association settings

---

## 4. Build from Source (Any Linux Distribution)

### Install Dependencies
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

### Compile, Test & Run
```bash
git clone https://github.com/eyaqubali/lx-notepad.git
cd lx-notepad
cargo test --release
cargo build --release
./target/release/lx-notepad
```

### Build Installers Locally
```bash
./scripts/build-deb.sh       # Produces dist/lx-notepad_<version>_amd64.deb
./scripts/build-appimage.sh  # Requires appimagetool in PATH
```

---

## 5. Uninstall

### Snap
```bash
sudo snap remove --purge lx-notepad
```

### `.deb` (APT)
```bash
sudo apt remove --purge lx-notepad
```

### Remove Saved Local App Data (Optional)
> **Warning:** This permanently deletes local notes and settings. Export an encrypted `.ppbackup` first if you want to keep your notes.

```bash
rm -rf ~/.local/share/lx-notepad ~/.config/lx-notepad ~/.cache/lx-notepad
```
