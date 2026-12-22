# Features & Supported Formats

## Editor & Tabbed Workflow

- **Unlimited draggable tabs** with floating drag preview and clear left/right drop indicators.
- **Single-tab hold-to-drag** moves the window naturally.
- **Pin tabs**, **duplicate tab**, **rename tab**, **read-only lock toggle**, **reopen closed tab** (`Ctrl+Shift+T`).
- **Context menu safeguards:** *Close Other Tabs* and *Close All Tabs* are disabled when only one tab is open, and pinned tabs are excluded from bulk close.
- **Autosave** 500 ms after typing stops, at least every 2 s during continuous typing, and on close, lock, logout, and `SIGTERM`. No annoying save prompts for notes.
- **Full session restore** — restores open tabs, order, cursor position, and scroll position.
- **All Notes & Trash** (`Ctrl+Shift+O`) with tags, created/modified timestamps, and confirmation only on permanent deletion.
- **Quick Note Switcher** (`Ctrl+K`) — jump to any note instantly by title without opening a side panel.
- **Focus / Zen Mode** (`Ctrl+Shift+J`) — hides menu and status bars. Exit anytime with `Esc` or the floating **Exit Focus** pill button.
- **Themes:** Flat Light, Dark, and System themes with thin dividers and a slim rounded scrollbar.
- **Typography & Display:** Custom font picker, zoom (`50%–300%`), optional line numbers, tab width (`2`/`4`/`8`), spaces vs. tabs, show whitespace/line endings, word wrap, and auto-pair brackets/quotes.
- **Open Link in Browser** (`Ctrl+Shift+U` or *Edit → Open Link in Browser*) — validates `http://`/`https://` URLs and hands them off to your default browser only when you explicitly ask.

---

## Smart Plain-Text Lists & Formatting

- Bullet lists (`• `), numbered lists (`1. `), and checklists (`- [ ] ` / `- [x] `)
- Smart `Enter` continues lists and exits cleanly on an empty marker
- Nested list renumbering
- `Tab` / `Shift+Tab` indent and outdent
- Duplicate line (`Ctrl+D`), move line up/down (`Alt+Up` / `Alt+Down`)
- Sort lines, trim trailing whitespace, remove blank lines, and Unicode-safe case conversion

---

## Search, Unicode & Large Files

- **Inline Find & Replace** (`Ctrl+F` / `Ctrl+H`) with case-sensitive, whole-word, and **PCRE2 regex** (`.*`) options
- **Search All Notes** (`Ctrl+Shift+F`) and **Go to Line** (`Ctrl+G`)
- **Unicode & RTL:** Accurate Bengali, Arabic (RTL), and emoji grapheme/word counting
- **Background text statistics:** Word, character, line, paragraph, UTF-8 byte size, and estimated reading time computed off-thread so large pastes stay responsive
  - Benchmarked in release mode: **10 MB** (`146 ms` stats, `104 ms` encrypted write) and **50 MB** (`718 ms` stats)

---

## 28 Supported Plain-Text Formats

| Category | Extensions |
|---|---|
| **Text** | `.txt`, `.md`, `.log` |
| **Data & Settings** | `.csv`, `.tsv`, `.json`, `.xml`, `.yaml`, `.yml`, `.toml`, `.ini`, `.conf` |
| **Code** | `.sh`, `.py`, `.js`, `.ts`, `.html`, `.css`, `.rs`, `.dart`, `.kt`, `.java`, `.c`, `.cpp`, `.h`, `.sql` |
| **Subtitles** | `.srt`, `.vtt` |

### Rules for Opened Disk Files
- **Stay at original location** and remain **unencrypted** — clearly marked with a `DISK` badge and `File · unencrypted` label.
- **Unsaved edits** are stored inside the encrypted vault until you press `Ctrl+S` to write back to the original file.
- **External change detection** warns you if another program modified the file on disk.
- **Copy into Notes (Encrypted)** creates an encrypted copy in your vault without deleting the original file.
- **Encoding & line-ending preservation:** Detects and preserves **UTF-8**, **UTF-8 BOM**, **UTF-16 LE/BE**, and legacy **Windows-1252**, plus **LF / CRLF**.
- **Safety:** Never executes scripts, never renders HTML, and shows a friendly message for unsupported binary formats (e.g., `.docx`, `.pdf`, images).
- **Default App page:** Opt-in checkboxes in *Settings → Default App* (verified against `shared-mime-info`; `.ts` uses `text/vnd.trolltech.linguist` rather than `video/mp2t`).
