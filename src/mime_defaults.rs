//! MIME type mapping for all 58 plain-text formats, verified against Ubuntu's
//! `shared-mime-info` (`/usr/share/mime/globs2`).
//!
//! Only modifies user defaults via `xdg-mime` when explicitly chosen in Settings.

use std::process::Command;

pub const DESKTOP_ID: &str = "com.progomon.LxNotepad.desktop";

#[derive(Debug, Clone, Copy)]
pub struct FormatMimeEntry {
    pub ext: &'static str,
    pub mime: &'static str,
    /// Optional caveat shown in Settings (e.g., `.ts` collision or missing shared-mime glob).
    pub note: Option<&'static str>,
}

/// Everyday notepad, note, doc, patch, and subtitle MIME types safe for the
/// one-click "Recommended" preset (never includes code/browser formats like
/// `.rs`, `.py`, `.js`, `.html`, `.css`, `.json`, `.xml`, etc.).
pub const RECOMMENDED_MIMES: [&str; 9] = [
    "text/plain",           // .txt (+ shared .ini/.conf/.cfg/.env etc.)
    "text/markdown",        // .md
    "text/x-log",           // .log
    "application/x-subrip", // .srt
    "text/vtt",             // .vtt
    "text/x-ssa",           // .ass (subtitle, not audio/aac)
    "text/x-rst",           // .rst
    "text/org",             // .org
    "text/x-patch",         // .diff, .patch
];

/// Returns true if `mime` is part of the everyday "Recommended" notepad preset.
pub fn is_recommended_mime(mime: &str) -> bool {
    RECOMMENDED_MIMES.contains(&mime)
}

/// Verified mapping for all 58 supported extensions (0 automatic defaults on install).
pub const FORMAT_MIMES: [FormatMimeEntry; 58] = [
    // Text (3)
    FormatMimeEntry { ext: "txt", mime: "text/plain", note: None },
    FormatMimeEntry { ext: "md", mime: "text/markdown", note: None },
    FormatMimeEntry { ext: "log", mime: "text/x-log", note: None },
    // Data & settings (18)
    FormatMimeEntry { ext: "csv", mime: "text/csv", note: None },
    FormatMimeEntry { ext: "tsv", mime: "text/tab-separated-values", note: None },
    FormatMimeEntry { ext: "json", mime: "application/json", note: None },
    FormatMimeEntry { ext: "ndjson", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "xml", mime: "application/xml", note: None },
    FormatMimeEntry { ext: "yaml", mime: "application/yaml", note: None },
    FormatMimeEntry { ext: "yml", mime: "application/yaml", note: Some("Shares application/yaml with .yaml") },
    FormatMimeEntry { ext: "toml", mime: "application/toml", note: None },
    FormatMimeEntry { ext: "ini", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "conf", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "cfg", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "properties", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "env", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "editorconfig", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "graphql", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "lock", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "tf", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "cmake", mime: "text/x-cmake", note: None },
    // Code & scripts (29)
    FormatMimeEntry { ext: "sh", mime: "application/x-shellscript", note: None },
    FormatMimeEntry { ext: "bash", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "zsh", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "fish", mime: "application/x-fishscript", note: None },
    FormatMimeEntry { ext: "py", mime: "text/x-python", note: None },
    FormatMimeEntry { ext: "js", mime: "text/javascript", note: None },
    FormatMimeEntry { ext: "mjs", mime: "text/javascript", note: Some("Shares text/javascript with .js") },
    FormatMimeEntry { ext: "cjs", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "jsx", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry {
        ext: "ts",
        mime: "text/vnd.trolltech.linguist",
        note: Some("shared-mime-info maps .ts to video/mp2t & Qt Linguist, not TypeScript"),
    },
    FormatMimeEntry {
        ext: "tsx",
        mime: "text/plain",
        note: Some("shared-mime-info maps .tsx to Tiled map XML, not TypeScript JSX"),
    },
    FormatMimeEntry { ext: "html", mime: "text/html", note: None },
    FormatMimeEntry { ext: "css", mime: "text/css", note: None },
    FormatMimeEntry { ext: "rs", mime: "text/rust", note: None },
    FormatMimeEntry { ext: "go", mime: "text/x-go", note: None },
    FormatMimeEntry { ext: "php", mime: "application/x-php", note: None },
    FormatMimeEntry { ext: "rb", mime: "application/x-ruby", note: None },
    FormatMimeEntry { ext: "swift", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "lua", mime: "text/x-lua", note: None },
    FormatMimeEntry { ext: "r", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "scala", mime: "text/x-scala", note: None },
    FormatMimeEntry { ext: "dart", mime: "application/vnd.dart", note: None },
    FormatMimeEntry { ext: "kt", mime: "text/x-kotlin", note: None },
    FormatMimeEntry { ext: "java", mime: "text/x-java", note: None },
    FormatMimeEntry { ext: "c", mime: "text/x-csrc", note: None },
    FormatMimeEntry { ext: "cpp", mime: "text/x-c++src", note: None },
    FormatMimeEntry { ext: "h", mime: "text/x-chdr", note: None },
    FormatMimeEntry { ext: "sql", mime: "application/sql", note: None },
    FormatMimeEntry { ext: "gradle", mime: "text/x-gradle", note: None },
    // Docs, diffs & subtitles (8)
    FormatMimeEntry { ext: "rst", mime: "text/x-rst", note: None },
    FormatMimeEntry { ext: "org", mime: "text/org", note: None },
    FormatMimeEntry { ext: "tex", mime: "text/x-tex", note: None },
    FormatMimeEntry { ext: "diff", mime: "text/x-patch", note: None },
    FormatMimeEntry { ext: "patch", mime: "text/x-patch", note: Some("Shares text/x-patch with .diff") },
    FormatMimeEntry { ext: "srt", mime: "application/x-subrip", note: None },
    FormatMimeEntry { ext: "vtt", mime: "text/vtt", note: None },
    FormatMimeEntry {
        ext: "ass",
        mime: "text/x-ssa",
        note: Some("Uses text/x-ssa subtitle MIME (not audio/aac)"),
    },
];

/// Queries the current default `.desktop` handler for `mime` via `xdg-mime`.
pub fn query_default_handler(mime: &str) -> Option<String> {
    let output = Command::new("xdg-mime")
        .args(["query", "default", mime])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if val.is_empty() { None } else { Some(val) }
}

/// Sets `desktop_id` as the default handler for `mime` via `xdg-mime`.
pub fn set_default_handler(mime: &str, desktop_id: &str) -> Result<(), String> {
    let status = Command::new("xdg-mime")
        .args(["default", desktop_id, mime])
        .status()
        .map_err(|e| format!("Failed to run xdg-mime: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("xdg-mime exited with status {status} for {mime}"))
    }
}

/// Removes `desktop_id` from `[Default Applications]` for `mime` in a `mimeapps.list` string.
/// Returns `(updated_content, changed)`. Other sections and MIME entries are untouched.
pub fn remove_desktop_from_mimeapps(
    content: &str,
    mime: &str,
    desktop_id: &str,
) -> (String, bool) {
    let mut out = Vec::new();
    let mut in_default_section = false;
    let mut changed = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_default_section = trimmed == "[Default Applications]";
            out.push(line.to_string());
            continue;
        }
        if in_default_section
            && let Some((key, val)) = line.split_once('=')
            && key.trim() == mime
        {
            let kept: Vec<&str> = val
                .split(';')
                .map(str::trim)
                .filter(|item| !item.is_empty() && *item != desktop_id)
                .collect();
            let original_count = val.split(';').filter(|item| !item.trim().is_empty()).count();
            if kept.len() != original_count {
                changed = true;
                if !kept.is_empty() {
                    out.push(format!("{mime}={};", kept.join(";")));
                }
                continue;
            }
        }
        out.push(line.to_string());
    }

    let mut result = out.join("\n");
    if content.ends_with('\n') && !result.is_empty() {
        result.push('\n');
    }
    (result, changed)
}

/// Removes `desktop_id` as the default handler for `mime` in `~/.config/mimeapps.list`,
/// allowing the desktop environment to fall back to the previous/system default app.
pub fn remove_default_handler(mime: &str, desktop_id: &str) -> Result<bool, String> {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .ok_or_else(|| "Could not locate config directory.".to_string())?;
    let path = config_dir.join("mimeapps.list");
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("Could not read mimeapps.list: {e}")),
    };
    let (updated, changed) = remove_desktop_from_mimeapps(&content, mime, desktop_id);
    if !changed {
        return Ok(false);
    }
    std::fs::write(&path, updated)
        .map_err(|e| format!("Could not update mimeapps.list: {e}"))?;
    Ok(true)
}

/// Returns true if `com.progomon.LxNotepad.desktop` is installed on the host system.
pub fn is_desktop_file_installed() -> bool {
    let mut candidates = vec![
        std::path::PathBuf::from("/usr/share/applications").join(DESKTOP_ID),
        std::path::PathBuf::from("/usr/local/share/applications").join(DESKTOP_ID),
    ];
    if let Some(xdg_data) = std::env::var_os("XDG_DATA_HOME") {
        candidates.push(std::path::PathBuf::from(xdg_data).join("applications").join(DESKTOP_ID));
    } else if let Some(home) = std::env::var_os("HOME") {
        candidates.push(
            std::path::PathBuf::from(home)
                .join(".local/share/applications")
                .join(DESKTOP_ID),
        );
    }
    candidates.iter().any(|p| p.exists())
}

/// One-time automatic setup: sets Lx Notepad as default for the everyday
/// `RECOMMENDED_MIMES` plus any supported MIME type that currently has no
/// default app on the system. Already-assigned code/browser formats are never touched.
pub fn apply_recommended_defaults_once() -> (usize, usize) {
    if is_sandboxed() {
        return (0, 0);
    }
    let mut seen = std::collections::HashSet::new();
    let mut applied = 0usize;
    let mut errors = 0usize;
    for entry in FORMAT_MIMES {
        if !seen.insert(entry.mime) {
            continue;
        }
        let should_set =
            is_recommended_mime(entry.mime) || query_default_handler(entry.mime).is_none();
        if should_set {
            match set_default_handler(entry.mime, DESKTOP_ID) {
                Ok(()) => applied += 1,
                Err(_) => errors += 1,
            }
        }
    }
    (applied, errors)
}

/// Returns true if Lx Notepad is running inside a Flatpak or Snap sandbox,
/// where host default file associations cannot be modified via `xdg-mime`.
pub fn is_sandboxed() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
        || std::env::var_os("SNAP").is_some_and(|v| !v.is_empty())
}

/// Returns true if Lx Notepad is currently configured as the default handler for `mime`.
pub fn is_app_default(mime: &str) -> bool {
    query_default_handler(mime).as_deref() == Some(DESKTOP_ID)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_desktop_from_mimeapps_cleans_only_target_entry() {
        let sample = "[Default Applications]\n\
                      text/plain=com.progomon.LxNotepad.desktop\n\
                      text/rust=com.progomon.LxNotepad.desktop;code.desktop;\n\
                      text/markdown=org.gnome.TextEditor.desktop;\n\
                      [Added Associations]\n\
                      text/plain=com.progomon.LxNotepad.desktop;\n";

        let (after_plain, changed_plain) =
            remove_desktop_from_mimeapps(sample, "text/plain", DESKTOP_ID);
        assert!(changed_plain);
        assert!(!after_plain.contains("text/plain=com.progomon.LxNotepad.desktop\n"));
        // Preserves [Added Associations] and other defaults
        assert!(after_plain.contains("[Added Associations]\ntext/plain=com.progomon.LxNotepad.desktop;"));
        assert!(after_plain.contains("text/markdown=org.gnome.TextEditor.desktop;"));

        let (after_rust, changed_rust) =
            remove_desktop_from_mimeapps(&after_plain, "text/rust", DESKTOP_ID);
        assert!(changed_rust);
        assert!(after_rust.contains("text/rust=code.desktop;"));

        let (_, changed_again) =
            remove_desktop_from_mimeapps(&after_rust, "text/rust", DESKTOP_ID);
        assert!(!changed_again);
    }

    #[test]
    fn recommended_mimes_exclude_code_and_media() {
        for safe in [
            "text/plain",
            "text/markdown",
            "text/x-log",
            "application/x-subrip",
            "text/vtt",
            "text/x-ssa",
            "text/x-rst",
            "text/org",
            "text/x-patch",
        ] {
            assert!(is_recommended_mime(safe), "missing recommended MIME {safe}");
        }
        for dev_or_browser in [
            "text/rust",
            "text/x-python",
            "text/javascript",
            "text/html",
            "text/css",
            "application/json",
            "application/xml",
            "video/mp2t",
            "audio/aac",
            "application/x-tiled-tsx",
        ] {
            assert!(
                !is_recommended_mime(dev_or_browser),
                "should not include {dev_or_browser} in Recommended"
            );
        }
    }

    #[test]
    fn covers_all_58_formats() {
        assert_eq!(FORMAT_MIMES.len(), 58);
        let mut seen = std::collections::HashSet::new();
        for entry in FORMAT_MIMES {
            assert!(!entry.ext.is_empty());
            assert!(entry.mime.contains('/'));
            assert!(seen.insert(entry.ext), "duplicate ext .{}", entry.ext);
            // Guard against unsafe media/binary MIME collisions.
            assert_ne!(entry.mime, "video/mp2t");
            assert_ne!(entry.mime, "audio/aac");
            assert_ne!(entry.mime, "application/x-tiled-tsx");
        }
    }
}
