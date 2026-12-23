use std::fs;
use std::io::Write;
use std::path::Path;

use crate::text_stats::{LineEnding, convert_line_endings, detect_line_ending};

/// All 58 supported plain-text extensions (lowercase, without leading dot).
pub const SUPPORTED_EXTENSIONS: [&str; 58] = [
    // Text (3)
    "txt", "md", "log",
    // Data and settings (18)
    "csv", "tsv", "json", "ndjson", "xml", "yaml", "yml", "toml", "ini", "conf", "cfg",
    "properties", "env", "editorconfig", "graphql", "lock", "tf", "cmake",
    // Code and scripts (29)
    "sh", "bash", "zsh", "fish", "py", "js", "mjs", "cjs", "jsx", "ts", "tsx", "html", "css",
    "rs", "go", "php", "rb", "swift", "lua", "r", "scala", "dart", "kt", "java", "c", "cpp", "h",
    "sql", "gradle",
    // Docs, diffs, and subtitles (8)
    "rst", "org", "tex", "diff", "patch", "srt", "vtt", "ass",
];

/// Common extensionless and dotfile plain-text filenames (lowercase).
pub const SUPPORTED_FILENAMES: [&str; 15] = [
    "readme",
    "license",
    "notice",
    "changelog",
    "authors",
    "makefile",
    "dockerfile",
    "containerfile",
    ".gitignore",
    ".gitattributes",
    ".dockerignore",
    ".env",
    ".bashrc",
    ".zshrc",
    ".profile",
];

/// Known non-text/binary extensions rejected immediately before reading bytes.
const KNOWN_BINARY_EXTENSIONS: &[&str] = &[
    // Office & rich documents
    "doc", "docx", "odt", "rtf", "pdf", "xls", "xlsx", "ods", "ppt", "pptx", "odp", "epub",
    // Images
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff", "psd", "heic", "avif",
    // Archives & disk images
    "zip", "tar", "gz", "bz2", "xz", "zst", "7z", "rar", "iso", "dmg",
    // Audio & video
    "mp3", "wav", "ogg", "flac", "aac", "m4a", "mp4", "mkv", "webm", "avi", "mov", "wmv",
    // Executables, libraries, packages & databases
    "exe", "dll", "so", "dylib", "bin", "o", "a", "class", "pyc", "wasm", "deb", "rpm", "snap",
    "flatpak", "appimage", "sqlite", "db",
];

/// Safety cap (50 MiB) when inspecting unknown non-listed extensions as plain text.
const MAX_UNKNOWN_TEXT_BYTES: u64 = 50 * 1024 * 1024;

const UTF8_BOM: &[u8; 3] = b"\xEF\xBB\xBF";
const UTF16_LE_BOM: &[u8; 2] = b"\xFF\xFE";
const UTF16_BE_BOM: &[u8; 2] = b"\xFE\xFF";

/// Detected character encoding of a plain-text file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

impl FileEncoding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252",
        }
    }

    pub fn to_db_str(self) -> &'static str {
        match self {
            Self::Utf8 => "utf8",
            Self::Utf8Bom => "utf8-bom",
            Self::Utf16Le => "utf16-le",
            Self::Utf16Be => "utf16-be",
            Self::Windows1252 => "win1252",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "utf8-bom" => Self::Utf8Bom,
            "utf16-le" => Self::Utf16Le,
            "utf16-be" => Self::Utf16Be,
            "win1252" => Self::Windows1252,
            _ => Self::Utf8,
        }
    }
}

/// Official Windows-1252 mappings for bytes `0x80..=0x9F`.
const WIN1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

/// Metadata remembered for a tab backed by an unencrypted file on disk.
#[derive(Debug, Clone)]
pub struct ExternalFileInfo {
    pub path: std::path::PathBuf,
    pub encoding: FileEncoding,
    pub last_hash: u64,
}

/// Decoded plain-text document with preserved encoding and line endings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDocument {
    pub text: String,
    pub encoding: FileEncoding,
    pub line_ending: LineEnding,
}

/// Checks whether a file extension (with or without leading `.`) is supported.
pub fn is_supported_extension(ext: &str) -> bool {
    let normalized = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    SUPPORTED_EXTENSIONS.contains(&normalized.as_str())
}

/// Checks whether a filesystem path matches a known plain-text extension or filename.
pub fn is_supported_path(path: &Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        let lower_name = name.to_ascii_lowercase();
        if SUPPORTED_FILENAMES.contains(&lower_name.as_str()) {
            return true;
        }
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(is_supported_extension)
}

/// Checks whether a filesystem path has a known binary/non-text extension.
pub fn is_known_binary_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| KNOWN_BINARY_EXTENSIONS.contains(&e.as_str()))
}

/// Returns a friendly explanation when a file format is not supported.
pub fn unsupported_file_message(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("This file");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    let kind_hint = match ext.as_str() {
        "doc" | "docx" | "odt" | "rtf" | "epub" => {
            "Word and rich-text document files are not supported."
        }
        "pdf" => "PDF files cannot be opened in a plain-text editor.",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "psd"
        | "heic" | "avif" => "Image files cannot be opened in Lx Notepad.",
        "zip" | "tar" | "gz" | "bz2" | "xz" | "zst" | "7z" | "rar" | "iso" | "dmg" => {
            "Archive and disk-image files cannot be opened directly."
        }
        "mp3" | "wav" | "ogg" | "flac" | "aac" | "m4a" | "mp4" | "mkv" | "webm" | "avi"
        | "mov" | "wmv" => "Audio and video files are not supported.",
        "xls" | "xlsx" | "ods" | "ppt" | "pptx" | "odp" => {
            "Spreadsheet and presentation files are not supported."
        }
        "exe" | "dll" | "so" | "dylib" | "bin" | "o" | "a" | "class" | "pyc" | "wasm"
        | "deb" | "rpm" | "snap" | "flatpak" | "appimage" | "sqlite" | "db" => {
            "Binary, executable, package, and database files are not supported."
        }
        "" => "This file does not appear to be valid plain text.",
        _ => "This file does not appear to be valid plain text.",
    };

    format!(
        "Cannot open “{name}”. {kind_hint}\n\nLx Notepad opens 58 plain-text formats, common \
         dotfiles & extensionless text files (README, Makefile, Dockerfile, .gitignore, .env), \
         plus any valid UTF-8/UTF-16 plain-text file:\n\
         • Text: .txt, .md, .log\n\
         • Data & settings: .csv, .tsv, .json, .ndjson, .xml, .yaml, .yml, .toml, .ini, .conf, .cfg, .properties, .env, .editorconfig, .graphql, .lock, .tf, .cmake\n\
         • Code & scripts: .sh, .bash, .zsh, .fish, .py, .js, .mjs, .cjs, .jsx, .ts, .tsx, .html, .css, .rs, .go, .php, .rb, .swift, .lua, .r, .scala, .dart, .kt, .java, .c, .cpp, .h, .sql, .gradle\n\
         • Docs, diffs & subtitles: .rst, .org, .tex, .diff, .patch, .srt, .vtt, .ass"
    )
}

/// Fast deterministic 64-bit FNV-1a hash for external-change detection.
pub fn content_fingerprint(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Result<String, String> {
    if !bytes.len().is_multiple_of(2) {
        return Err("Invalid UTF-16 file length (odd number of bytes).".to_string());
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16(&units).map_err(|_| "Invalid UTF-16 surrogate sequence.".to_string())
}

fn encode_utf16(text: &str, little_endian: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + text.len() * 2);
    out.extend_from_slice(if little_endian { UTF16_LE_BOM } else { UTF16_BE_BOM });
    for unit in text.encode_utf16() {
        let pair = if little_endian {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        };
        out.extend_from_slice(&pair);
    }
    out
}

fn decode_win1252(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if (0x80..=0x9F).contains(&b) {
            out.push(WIN1252_HIGH[(b - 0x80) as usize]);
        } else {
            out.push(char::from(b));
        }
    }
    out
}

fn encode_win1252(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let code = ch as u32;
        if code <= 0x7F || (0xA0..=0xFF).contains(&code) {
            out.push(code as u8);
        } else if let Some(idx) = WIN1252_HIGH.iter().position(|&c| c == ch) {
            out.push(0x80 + idx as u8);
        } else {
            out.push(b'?');
        }
    }
    out
}

/// Decodes raw file bytes supporting UTF-8, UTF-8 BOM, UTF-16 LE/BE BOM, and legacy Windows-1252.
/// Rejects binary NUL-containing data (when not UTF-16).
pub fn decode_file_bytes(bytes: &[u8]) -> Result<DecodedDocument, String> {
    if bytes.starts_with(UTF16_LE_BOM) {
        let text = decode_utf16(&bytes[2..], true)?;
        let line_ending = detect_line_ending(&text);
        return Ok(DecodedDocument {
            text,
            encoding: FileEncoding::Utf16Le,
            line_ending,
        });
    }
    if bytes.starts_with(UTF16_BE_BOM) {
        let text = decode_utf16(&bytes[2..], false)?;
        let line_ending = detect_line_ending(&text);
        return Ok(DecodedDocument {
            text,
            encoding: FileEncoding::Utf16Be,
            line_ending,
        });
    }

    if bytes.contains(&0) {
        return Err(
            "This file appears to contain binary data and cannot be opened as plain text."
                .to_string(),
        );
    }

    if let Some(rest) = bytes.strip_prefix(UTF8_BOM) {
        if let Ok(text) = std::str::from_utf8(rest) {
            let text = text.to_string();
            let line_ending = detect_line_ending(&text);
            return Ok(DecodedDocument {
                text,
                encoding: FileEncoding::Utf8Bom,
                line_ending,
            });
        }
    }

    if let Ok(text) = std::str::from_utf8(bytes) {
        let text = text.to_string();
        let line_ending = detect_line_ending(&text);
        return Ok(DecodedDocument {
            text,
            encoding: FileEncoding::Utf8,
            line_ending,
        });
    }

    // Legacy Windows-1252 fallback (e.g., older .txt/.srt files).
    let text = decode_win1252(bytes);
    let line_ending = detect_line_ending(&text);
    Ok(DecodedDocument {
        text,
        encoding: FileEncoding::Windows1252,
        line_ending,
    })
}

/// Encodes buffer text back to bytes, preserving the file's original encoding and line endings.
pub fn encode_file_bytes(text: &str, encoding: FileEncoding, line_ending: LineEnding) -> Vec<u8> {
    let normalized = match line_ending {
        LineEnding::Mixed => text.to_string(),
        LineEnding::Lf | LineEnding::Crlf => convert_line_endings(text, line_ending),
    };
    match encoding {
        FileEncoding::Utf8 => normalized.into_bytes(),
        FileEncoding::Utf8Bom => {
            let mut out = Vec::with_capacity(3 + normalized.len());
            out.extend_from_slice(UTF8_BOM);
            out.extend_from_slice(normalized.as_bytes());
            out
        }
        FileEncoding::Utf16Le => encode_utf16(&normalized, true),
        FileEncoding::Utf16Be => encode_utf16(&normalized, false),
        FileEncoding::Windows1252 => encode_win1252(&normalized),
    }
}

/// Strict decoder for unknown extensions: accepts only valid UTF-8/UTF-16 text (no NUL bytes
/// outside UTF-16) so arbitrary binary blobs are never opened as garbled Windows-1252.
fn decode_unknown_text_bytes(bytes: &[u8], path: &Path) -> Result<DecodedDocument, String> {
    if bytes.starts_with(UTF16_LE_BOM) {
        let text = decode_utf16(&bytes[2..], true).map_err(|_| unsupported_file_message(path))?;
        let line_ending = detect_line_ending(&text);
        return Ok(DecodedDocument {
            text,
            encoding: FileEncoding::Utf16Le,
            line_ending,
        });
    }
    if bytes.starts_with(UTF16_BE_BOM) {
        let text = decode_utf16(&bytes[2..], false).map_err(|_| unsupported_file_message(path))?;
        let line_ending = detect_line_ending(&text);
        return Ok(DecodedDocument {
            text,
            encoding: FileEncoding::Utf16Be,
            line_ending,
        });
    }
    if bytes.contains(&0) {
        return Err(unsupported_file_message(path));
    }
    if let Some(rest) = bytes.strip_prefix(UTF8_BOM) {
        let text = std::str::from_utf8(rest)
            .map_err(|_| unsupported_file_message(path))?
            .to_string();
        let line_ending = detect_line_ending(&text);
        return Ok(DecodedDocument {
            text,
            encoding: FileEncoding::Utf8Bom,
            line_ending,
        });
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| unsupported_file_message(path))?
        .to_string();
    let line_ending = detect_line_ending(&text);
    Ok(DecodedDocument {
        text,
        encoding: FileEncoding::Utf8,
        line_ending,
    })
}

/// Reads and validates a plain-text file from disk.
/// Known binary extensions are rejected immediately; unknown extensions are accepted only
/// when they are valid UTF-8/UTF-16 plain text within the safety size limit.
pub fn load_external_file(path: &Path) -> Result<(DecodedDocument, ExternalFileInfo), String> {
    if is_known_binary_path(path) {
        return Err(unsupported_file_message(path));
    }
    let meta = fs::metadata(path).map_err(|e| format!("Could not read file info: {e}"))?;
    if !meta.is_file() {
        return Err("Only regular files can be opened in Lx Notepad.".to_string());
    }
    let is_known_text = is_supported_path(path);
    if !is_known_text && meta.len() > MAX_UNKNOWN_TEXT_BYTES {
        return Err(format!(
            "Cannot open this unknown file type because it exceeds 50 MB.\n\n{}",
            unsupported_file_message(path)
        ));
    }
    let bytes = fs::read(path).map_err(|e| format!("Could not read file: {e}"))?;
    let doc = if is_known_text {
        decode_file_bytes(&bytes)?
    } else {
        decode_unknown_text_bytes(&bytes, path)?
    };
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let info = ExternalFileInfo {
        path: canonical,
        encoding: doc.encoding,
        last_hash: content_fingerprint(&bytes),
    };
    Ok((doc, info))
}

/// Returns `true` if another program modified or replaced the file since it was last loaded/saved.
pub fn file_changed_on_disk(info: &ExternalFileInfo) -> bool {
    let Ok(bytes) = fs::read(&info.path) else {
        return false;
    };
    content_fingerprint(&bytes) != info.last_hash
}

/// Writes encoded bytes directly to `path` and flushes to disk without creating temp copies.
pub fn write_external_file(
    path: &Path,
    bytes: &[u8],
    encoding: FileEncoding,
) -> Result<ExternalFileInfo, String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .map_err(|e| format!("Could not save file: {e}"))?;
    file.write_all(bytes)
        .map_err(|e| format!("Could not write file: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("Could not flush file to disk: {e}"))?;
    drop(file);

    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Ok(ExternalFileInfo {
        path: canonical,
        encoding,
        last_hash: content_fingerprint(bytes),
    })
}

/// Display name for a file path (falls back to full path string).
pub fn file_display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn exact_58_supported_formats_and_15_filenames() {
        assert_eq!(SUPPORTED_EXTENSIONS.len(), 58);
        assert_eq!(SUPPORTED_FILENAMES.len(), 15);
        for ext in SUPPORTED_EXTENSIONS {
            assert!(is_supported_extension(ext), "missing .{ext}");
            assert!(is_supported_extension(&format!(".{}", ext.to_ascii_uppercase())));
        }
        // Check uniqueness
        let unique: std::collections::HashSet<&str> = SUPPORTED_EXTENSIONS.iter().copied().collect();
        assert_eq!(unique.len(), 58, "duplicate extension detected");

        for name in [
            "README",
            "LICENSE",
            "NOTICE",
            "CHANGELOG",
            "AUTHORS",
            "Makefile",
            "Dockerfile",
            "Containerfile",
            ".gitignore",
            ".gitattributes",
            ".dockerignore",
            ".env",
            ".bashrc",
            ".zshrc",
            ".profile",
        ] {
            assert!(is_supported_path(Path::new(name)), "missing filename {name}");
            assert!(
                is_supported_path(Path::new(&name.to_ascii_uppercase())),
                "missing uppercase filename {name}"
            );
        }
        for bad in ["docx", "pdf", "png", "jpg", "zip", "exe", "mp4", "sqlite", ""] {
            assert!(!is_supported_extension(bad), "should reject .{bad}");
        }
        for bad_path in ["report.docx", "scan.pdf", "photo.PNG", "archive.tar.gz", "app.deb"] {
            assert!(is_known_binary_path(Path::new(bad_path)), "should flag {bad_path}");
        }
    }

    #[test]
    fn friendly_unsupported_messages() {
        assert!(unsupported_file_message(&PathBuf::from("report.docx")).contains("Word"));
        assert!(unsupported_file_message(&PathBuf::from("scan.pdf")).contains("PDF"));
        assert!(unsupported_file_message(&PathBuf::from("photo.png")).contains("Image"));
        assert!(unsupported_file_message(&PathBuf::from("notes.docx")).contains("58 plain-text"));
    }

    #[test]
    fn smart_fallback_accepts_valid_utf8_and_rejects_binary() {
        let dir = std::env::temp_dir().join(format!("lx_notepad_fallback_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let custom = dir.join("component.vue");
        fs::write(&custom, "<template>Hello</template>\n").unwrap();
        let (doc, _) = load_external_file(&custom).unwrap();
        assert_eq!(doc.text, "<template>Hello</template>\n");
        assert_eq!(doc.encoding, FileEncoding::Utf8);

        let bin = dir.join("blob.unknown");
        fs::write(&bin, [0xFF, 0xFE, 0x00]).unwrap();
        assert!(load_external_file(&bin).is_err());

        let invalid_utf8 = dir.join("random.dat");
        fs::write(&invalid_utf8, [0x80, 0xFF, 0x99]).unwrap();
        assert!(load_external_file(&invalid_utf8).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn decode_and_encode_utf8_bom_utf16_and_win1252() {
        let raw_bom = b"\xEF\xBB\xBFhello\r\n\xe0\xa6\xac\xe0\xa6\xbe\xe0\xa6\x82\xe0\xa6\xb2\xe0\xa6\xbe\r\n";
        let doc = decode_file_bytes(raw_bom).unwrap();
        assert_eq!(doc.encoding, FileEncoding::Utf8Bom);
        assert_eq!(doc.line_ending, LineEnding::Crlf);
        assert_eq!(encode_file_bytes(&doc.text, doc.encoding, doc.line_ending), raw_bom);

        // UTF-16 LE with BOM
        let le_bytes = encode_file_bytes("Hi বাংলা\n", FileEncoding::Utf16Le, LineEnding::Lf);
        let le_doc = decode_file_bytes(&le_bytes).unwrap();
        assert_eq!(le_doc.encoding, FileEncoding::Utf16Le);
        assert_eq!(le_doc.text, "Hi বাংলা\n");

        // UTF-16 BE with BOM
        let be_bytes = encode_file_bytes("Hi مرحبا\r\n", FileEncoding::Utf16Be, LineEnding::Crlf);
        let be_doc = decode_file_bytes(&be_bytes).unwrap();
        assert_eq!(be_doc.encoding, FileEncoding::Utf16Be);
        assert_eq!(be_doc.text, "Hi مرحبا\r\n");

        // Legacy Windows-1252 (€10 “café”)
        let win_raw: &[u8] = &[0x80, b'1', b'0', b' ', 0x93, b'c', b'a', b'f', 0xE9, 0x94];
        let win_doc = decode_file_bytes(win_raw).unwrap();
        assert_eq!(win_doc.encoding, FileEncoding::Windows1252);
        assert_eq!(win_doc.text, "€10 “café”");
        assert_eq!(
            encode_file_bytes(&win_doc.text, FileEncoding::Windows1252, LineEnding::Lf),
            win_raw
        );
    }

    #[test]
    fn decode_rejects_binary_nul_bytes() {
        assert!(decode_file_bytes(b"hello\0world").is_err());
    }

    #[test]
    fn disk_load_save_and_external_change_detection() {
        let dir = std::env::temp_dir().join(format!("lx_notepad_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("note.txt");

        let initial_bytes = b"line1\r\nline2\r\n";
        let info = write_external_file(&file, initial_bytes, FileEncoding::Utf8).unwrap();
        assert!(!file_changed_on_disk(&info));

        let (doc, loaded) = load_external_file(&file).unwrap();
        assert_eq!(doc.text, "line1\r\nline2\r\n");
        assert_eq!(doc.line_ending, LineEnding::Crlf);
        assert_eq!(doc.encoding, FileEncoding::Utf8);
        assert!(!file_changed_on_disk(&loaded));

        fs::write(&file, b"line1\r\nchanged externally\r\n").unwrap();
        assert!(file_changed_on_disk(&loaded));

        let _ = fs::remove_dir_all(&dir);
    }
}
