# Troubleshooting & FAQ

## Harmless Terminal Warning (`Unable to open /proc/<pid>/root`)

When launching from a terminal, you may see:

```text
Gdk-WARNING: Failed to read portal settings: ... Unable to open /proc/<pid>/root
```

This is **expected and harmless**. Lx Notepad intentionally calls `prctl(PR_SET_DUMPABLE, 0)` at startup to block unprivileged process memory dumping and core dumps, which also blocks unprivileged `/proc/<pid>/root` inspection.

---

## Snap vs. `.deb` / `.AppImage` Behavior

- **Single-instance:** `.deb`, `.AppImage`, and source builds run single-instance — opening a file switches to its existing tab or opens a new tab in the running window.
- **Snap package:** Runs with `NON_UNIQUE` inside strict Snap confinement so it launches immediately without requiring a manually reviewed D-Bus slot from the Snap Store. Launching the Snap icon twice can open a second window.
- **Data location:**
  - `.deb` / `.AppImage` / source: `~/.local/share/lx-notepad/`
  - Snap: `~/snap/lx-notepad/current/.local/share/lx-notepad/`
- **Default App settings:** Disabled/restricted inside sandboxed packages (Snap/Flatpak); manage file associations in your desktop environment settings.

---

## Frequently Asked Questions

### Where is my notes data stored?
Inside an encrypted SQLCipher database (`notes.db`) in your user data directory (`~/.local/share/lx-notepad/` on native installs, or `~/snap/lx-notepad/current/.local/share/lx-notepad/` on Snap).

### What if I forget my password?
Use your **one-time recovery key** on the unlock screen to regain access and set a new password. If you lose **both** your password and recovery key, there is no backdoor — your encrypted notes cannot be recovered.

### Are files I open from disk encrypted?
No. External files stay at their original location and remain unencrypted (shown with a `DISK` badge). Unsaved edits are held inside the encrypted database until you press `Ctrl+S`. Use **Copy into Notes (Encrypted)** to save an encrypted copy inside your vault.

### Why is there no visible "Save" button?
Notes inside your vault **autosave** automatically (500 ms after typing stops, at least every 2 s during continuous typing, and on close/lock/`SIGTERM`). Use `Ctrl+S` only when writing back to an opened disk file, or `Ctrl+Shift+S` to export via *Save As…*.

### Is Lx Notepad on Flathub?
Not yet. Flathub requires at least ~2 months of public repository history before accepting a new submission. The Flatpak manifest (`com.progomon.LxNotepad.yml`) and offline Cargo sources are already prepared in the repository for future submission.

### How do I exit Focus / Zen mode?
Press **`Esc`**, press **`Ctrl+Shift+J`**, or click the floating **Exit Focus** button in the corner.

---

## Reporting a Bug

Please open an issue at **[github.com/eyaqubali/lx-notepad/issues](https://github.com/eyaqubali/lx-notepad/issues)** with:
- Your Linux distribution & version (e.g., Ubuntu 26.04)
- Install method (Snap, `.deb`, `.AppImage`, or source)
- Steps to reproduce and any terminal output from running `lx-notepad`
