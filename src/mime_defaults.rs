//! MIME type mapping for all 28 plain-text formats, verified against Ubuntu's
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

/// Verified mapping for all 28 supported formats.
pub const FORMAT_MIMES: [FormatMimeEntry; 28] = [
    FormatMimeEntry { ext: "txt", mime: "text/plain", note: None },
    FormatMimeEntry { ext: "md", mime: "text/markdown", note: None },
    FormatMimeEntry { ext: "log", mime: "text/x-log", note: None },
    FormatMimeEntry { ext: "csv", mime: "text/csv", note: None },
    FormatMimeEntry { ext: "tsv", mime: "text/tab-separated-values", note: None },
    FormatMimeEntry { ext: "json", mime: "application/json", note: None },
    FormatMimeEntry { ext: "xml", mime: "application/xml", note: None },
    FormatMimeEntry { ext: "yaml", mime: "application/yaml", note: None },
    FormatMimeEntry { ext: "yml", mime: "application/yaml", note: Some("Shares application/yaml with .yaml") },
    FormatMimeEntry { ext: "toml", mime: "application/toml", note: None },
    FormatMimeEntry { ext: "ini", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "conf", mime: "text/plain", note: Some("No dedicated glob in shared-mime-info") },
    FormatMimeEntry { ext: "sh", mime: "application/x-shellscript", note: None },
    FormatMimeEntry { ext: "py", mime: "text/x-python", note: None },
    FormatMimeEntry { ext: "js", mime: "text/javascript", note: None },
    FormatMimeEntry {
        ext: "ts",
        mime: "text/vnd.trolltech.linguist",
        note: Some("shared-mime-info maps .ts to video/mp2t & Qt Linguist, not TypeScript"),
    },
    FormatMimeEntry { ext: "html", mime: "text/html", note: None },
    FormatMimeEntry { ext: "css", mime: "text/css", note: None },
    FormatMimeEntry { ext: "rs", mime: "text/rust", note: None },
    FormatMimeEntry { ext: "dart", mime: "application/vnd.dart", note: None },
    FormatMimeEntry { ext: "kt", mime: "text/x-kotlin", note: None },
    FormatMimeEntry { ext: "java", mime: "text/x-java", note: None },
    FormatMimeEntry { ext: "c", mime: "text/x-csrc", note: None },
    FormatMimeEntry { ext: "cpp", mime: "text/x-c++src", note: None },
    FormatMimeEntry { ext: "h", mime: "text/x-chdr", note: None },
    FormatMimeEntry { ext: "sql", mime: "application/sql", note: None },
    FormatMimeEntry { ext: "srt", mime: "application/x-subrip", note: None },
    FormatMimeEntry { ext: "vtt", mime: "text/vtt", note: None },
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
    fn covers_all_28_formats() {
        assert_eq!(FORMAT_MIMES.len(), 28);
        for entry in FORMAT_MIMES {
            assert!(!entry.ext.is_empty());
            assert!(entry.mime.contains('/'));
        }
    }
}
