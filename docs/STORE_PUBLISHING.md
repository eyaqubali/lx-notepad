# Publishing Lx Notepad to Snap Store & Flathub

Complete step-by-step guide to publish **Lx Notepad** (by [Progomon](https://progomon.com), developed by [eyaqubali](https://eyaqubali.com)) to Linux App Centers.

---

## Before Both Stores (Do Once)

1. Push the latest `v0.1.1` commit & tag to GitHub (`git push && git tag v0.1.1 && git push origin v0.1.1`).
2. Add **2–3 clean screenshots** under `screenshots/` in your GitHub repo (`light.png`, `dark.png`, `unlock.png`).
3. Uncomment the `<screenshots>` block inside `data/com.progomon.LxNotepad.metainfo.xml` and update the image URLs if needed.
4. Validate metadata (if `appstreamcli` is installed):
   ```bash
   appstreamcli validate --pedantic data/com.progomon.LxNotepad.metainfo.xml
   ```

---

## 1. Snap Store (Ubuntu App Center)

The manifest is ready at `snap/snapcraft.yaml`.

### Install Snapcraft & LXD (once)
```bash
sudo snap install snapcraft --classic
sudo snap install lxd
sudo lxd init --auto
```

### Register, Build, Test & Publish
```bash
cd /home/eyaqub-ali/Projects/lx-notepad

# 1. Log in to your free Snapcraft account (https://snapcraft.io)
snapcraft login

# 2. Register the app name (once)
snapcraft register lx-notepad

# 3. Build the .snap package
snapcraft

# 4. Test installing locally
sudo snap install --dangerous lx-notepad_*.snap
lx-notepad

# 5. Upload & publish to the stable channel
snapcraft upload --release=stable lx-notepad_*.snap
```

### Notes for Snap Reviewers
- `password-manager-service` is used optionally for the Secret Service session keyring (so password mode unlocks once per Linux login session). Users can still run Lx Notepad cleanly without connecting it.
- If `snapcraft` reports a GTK4/libadwaita version mismatch with `core24`'s `gnome` extension, verify the SDK version provided by `gnome-46-2404` or adjust the `gtk4` / `libadwaita` feature flags in `Cargo.toml` accordingly.
- After publishing, fill out the store listing page at https://snapcraft.io/lx-notepad/listing (icon, screenshots, `progomon.com`, `eyaqubali.com`, MIT license).

---

## 2. Flathub (All Linux Distros: GNOME Software, KDE Discover, Mint, Fedora, Arch)

The manifest is ready at `com.progomon.LxNotepad.yml`. Notice it requests **NO `--share=network` permission**, verifying Lx Notepad's 100% offline promise at the OS sandbox level.

### Install Flatpak tools (once)
```bash
sudo apt install -y flatpak flatpak-builder python3-pip
flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install -y flathub org.gnome.Platform//50 org.gnome.Sdk//50 org.freedesktop.Sdk.Extension.rust-stable//25.08 org.flatpak.Builder
```

### Generate Offline Cargo Sources & Test Build
```bash
cd /home/eyaqub-ali/Projects/lx-notepad

# 1. Generate cargo-sources.json from Cargo.lock
curl -fsSLO https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/master/cargo/flatpak-cargo-generator.py
python3 flatpak-cargo-generator.py Cargo.lock -o cargo-sources.json

# 2. Pin the exact Git commit SHA for tag v0.1.1 in com.progomon.LxNotepad.yml
git rev-parse v0.1.1^{}

# 3. Validate manifest with Flathub linter
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest com.progomon.LxNotepad.yml

# 4. Build & test locally
flatpak-builder --force-clean --user --install build-dir com.progomon.LxNotepad.yml
flatpak run com.progomon.LxNotepad
```

### Submit to Flathub
1. Fork **https://github.com/flathub/flathub** on GitHub.
2. Create a new branch named `com.progomon.LxNotepad`.
3. Add `com.progomon.LxNotepad.yml` and `cargo-sources.json` to that branch.
4. Ensure `<screenshots>` in `data/com.progomon.LxNotepad.metainfo.xml` are uncommented and point to **pinned tag/commit URLs** (never `main`).
5. Open a **Pull Request** against `flathub/flathub` (`new-pr` branch) following the official checklist at https://docs.flathub.org/docs/for-app-authors/submission.
6. Note for reviewers: Lx Notepad uses `--filesystem=home` so users can open and edit any of the 28 plain-text formats directly from disk, and requests zero network permissions.
