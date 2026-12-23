//! Safe URL extraction and validation for user-initiated "Open Link in Browser".
//!
//! Only `http://` and `https://` URLs are accepted. Lx Notepad itself performs zero network
//! requests — launching delegates directly to the desktop's default browser via GIO.

/// Validates and normalizes a candidate URL (only `http://` or `https://`).
pub fn sanitize_web_url(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_matches(|c: char| matches!(c, '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';'));
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    let after_scheme = if lower.starts_with("https://") {
        &trimmed[8..]
    } else {
        &trimmed[7..]
    };
    // Require a non-empty host without whitespace or control characters.
    let host_part = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_only = host_part.split(':').next().unwrap_or("");
    if host_only.is_empty()
        || (!host_only.contains('.') && !host_only.eq_ignore_ascii_case("localhost"))
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// Extracts an `http://` or `https://` URL from selected text, or around `cursor_col` in `line`.
pub fn extract_link(selection: Option<&str>, line: &str, cursor_col: usize) -> Option<String> {
    if let Some(sel) = selection
        && let Some(url) = sanitize_web_url(sel)
    {
        return Some(url);
    }
    if let Some(url) = crate::md_format::extract_markdown_link_url(line, cursor_col) {
        return Some(url);
    }
    // Scan whitespace-separated tokens on the current line containing the cursor.
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let cursor_byte = chars
        .get(cursor_col)
        .map(|(i, _)| *i)
        .unwrap_or(line.len());

    let mut pos = 0;
    for part in line.split_whitespace() {
        let Some(rel) = line[pos..].find(part) else {
            break;
        };
        let start = pos + rel;
        let end = start + part.len();
        pos = end;
        if cursor_byte >= start && cursor_byte <= end
            && let Some(url) = sanitize_web_url(part)
        {
            return Some(url);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_http_and_https_only() {
        assert_eq!(
            sanitize_web_url("https://example.com/docs"),
            Some("https://example.com/docs".to_string())
        );
        assert_eq!(
            sanitize_web_url("  (http://localhost:8080/test)  "),
            Some("http://localhost:8080/test".to_string())
        );
        assert_eq!(sanitize_web_url("javascript:alert(1)"), None);
        assert_eq!(sanitize_web_url("file:///etc/passwd"), None);
        assert_eq!(sanitize_web_url("data:text/html,hi"), None);
        assert_eq!(sanitize_web_url("https://"), None);
        assert_eq!(sanitize_web_url("https://exa mple.com"), None);
    }

    #[test]
    fn extracts_from_selection_or_cursor_token() {
        let line = "Visit https://rust-lang.org today!";
        assert_eq!(
            extract_link(None, line, 10),
            Some("https://rust-lang.org".to_string())
        );
        assert_eq!(extract_link(None, line, 1), None);
        assert_eq!(
            extract_link(Some("https://crates.io"), line, 1),
            Some("https://crates.io".to_string())
        );
    }
}
