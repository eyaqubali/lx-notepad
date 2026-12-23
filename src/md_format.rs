//! Plain-text Markdown formatting toolbar actions and live `GtkTextTag` visual styling.
//!
//! All notes remain 100% pure plain text inside SQLCipher and exported `.txt`/`.md` files
//! (no HTML, no rich-text binary blobs, zero loss of content). Visual styling uses reversible
//! `GtkTextTag` overlays capped at 100k characters so 10 MB and 50 MB pastes stay instant.

use std::rc::Rc;

use adw::prelude::*;
use gtk4::pango;
use libadwaita as adw;
use sourceview5 as sv;

use crate::link_util::sanitize_web_url;
use crate::window::WindowState;

/// Skip live visual scanning beyond this many characters to keep giant pastes blazing fast.
pub const MAX_MD_STYLE_CHARS: i32 = 100_000;

/// Style kinds applied via `GtkTextTag` overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MdSpanKind {
    H1,
    H2,
    H3,
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    Marker,
}

/// A char-indexed span inside a buffer string (safe for Bengali, Arabic, and emoji).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MdSpan {
    pub kind: MdSpanKind,
    pub start_char: i32,
    pub end_char: i32,
}

/// Holds reusable `GtkTextTag` instances owned by a single tab's `sourceview5::Buffer`.
pub struct MdTags {
    h1: gtk4::TextTag,
    h2: gtk4::TextTag,
    h3: gtk4::TextTag,
    bold: gtk4::TextTag,
    italic: gtk4::TextTag,
    strike: gtk4::TextTag,
    code: gtk4::TextTag,
    link: gtk4::TextTag,
    marker: gtk4::TextTag,
}

/// Active formatting state at the current cursor position (used to highlight toolbar buttons).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MdActiveState {
    /// `0` = normal text, `1` = H1, `2` = H2, `3` = H3.
    pub heading: u8,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
}

impl MdTags {
    pub fn new(buffer: &sv::Buffer, dark_mode: bool) -> Self {
        let h1 = buffer.create_tag(Some("progopad-md-h1"), &[]).expect("create h1 tag");
        h1.set_weight(700);
        h1.set_scale(1.65);

        let h2 = buffer.create_tag(Some("progopad-md-h2"), &[]).expect("create h2 tag");
        h2.set_weight(700);
        h2.set_scale(1.35);

        let h3 = buffer.create_tag(Some("progopad-md-h3"), &[]).expect("create h3 tag");
        h3.set_weight(700);
        h3.set_scale(1.16);

        let bold = buffer.create_tag(Some("progopad-md-bold"), &[]).expect("create bold tag");
        bold.set_weight(700);

        let italic = buffer.create_tag(Some("progopad-md-italic"), &[]).expect("create italic tag");
        italic.set_style(pango::Style::Italic);

        let strike = buffer.create_tag(Some("progopad-md-strike"), &[]).expect("create strike tag");
        strike.set_strikethrough(true);

        let code = buffer.create_tag(Some("progopad-md-code"), &[]).expect("create code tag");

        let link = buffer.create_tag(Some("progopad-md-link"), &[]).expect("create link tag");
        link.set_underline(pango::Underline::Single);

        let marker = buffer.create_tag(Some("progopad-md-marker"), &[]).expect("create marker tag");
        marker.set_invisible(true);

        let tags = Self {
            h1,
            h2,
            h3,
            bold,
            italic,
            strike,
            code,
            link,
            marker,
        };
        tags.update_theme(dark_mode);
        tags
    }

    /// Returns the safe `http://` / `https://` URL at `iter` if `iter` sits on a link
    /// (works cleanly even when Markdown brackets and `(url)` markers are hidden).
    pub fn url_at_iter(&self, buffer: &sv::Buffer, iter: &gtk4::TextIter) -> Option<String> {
        if !iter.has_tag(&self.link) {
            return None;
        }
        let line_start = buffer.iter_at_line(iter.line())?;
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let col = iter.line_offset().max(0) as usize;
        // Must pass `include_hidden_chars = true` so hidden `](https://...)` is read!
        let line = buffer.text(&line_start, &line_end, true);
        crate::link_util::extract_link(None, &line, col)
    }

    pub fn set_markers_visible(&self, visible: bool) {
        self.marker.set_invisible(!visible);
    }

    /// Reads the active Markdown style at the cursor (or selection start) in O(1).
    /// Bold and Italic are completely independent and combine cleanly with `pending_*` flags.
    pub fn active_state_at_cursor(&self, buffer: &sv::Buffer) -> MdActiveState {
        let iter = match buffer.selection_bounds() {
            Some((s, _)) => s,
            None => buffer.iter_at_mark(&buffer.get_insert()),
        };
        let heading = if iter.has_tag(&self.h1) {
            1
        } else if iter.has_tag(&self.h2) {
            2
        } else if iter.has_tag(&self.h3) {
            3
        } else {
            0
        };
        let mut bold = iter.has_tag(&self.bold);
        let mut italic = iter.has_tag(&self.italic);
        let mut strike = iter.has_tag(&self.strike);
        let mut code = iter.has_tag(&self.code);

        // When cursor sits at the exact end of a styled word (right before hidden closing marker),
        // reflect that style as active so clicking B/I exits cleanly past the closing marker.
        if !buffer.has_selection()
            && let Some(line_start) = buffer.iter_at_line(iter.line())
        {
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, true);
            let col = iter.line_offset().max(0) as usize;
            let ls_off = line_start.offset();
            if !bold && find_enclosing_marker_on_line(&line_text, ls_off, col, col, "**").is_some() {
                bold = true;
            }
            if !italic && find_enclosing_marker_on_line(&line_text, ls_off, col, col, "*").is_some() {
                italic = true;
            }
            if !strike && find_enclosing_marker_on_line(&line_text, ls_off, col, col, "~~").is_some() {
                strike = true;
            }
            if !code && find_enclosing_marker_on_line(&line_text, ls_off, col, col, "`").is_some() {
                code = true;
            }
        }

        MdActiveState {
            heading,
            bold,
            italic,
            strike,
            code,
        }
    }

    pub fn update_theme(&self, dark_mode: bool) {
        if dark_mode {
            self.link.set_foreground(Some("#60A5FA"));
            self.marker.set_foreground(Some("#6E7785"));
            self.code.set_background(Some("#2D333D"));
            self.code.set_foreground(Some("#E6EDF3"));
        } else {
            self.link.set_foreground(Some("#0B63CE"));
            self.marker.set_foreground(Some("#9AA3AE"));
            self.code.set_background(Some("#EDF1F5"));
            self.code.set_foreground(Some("#1F242B"));
        }
    }

    pub fn clear(&self, buffer: &sv::Buffer) {
        let start = buffer.start_iter();
        let end = buffer.end_iter();
        for tag in [
            &self.h1,
            &self.h2,
            &self.h3,
            &self.bold,
            &self.italic,
            &self.strike,
            &self.code,
            &self.link,
            &self.marker,
        ] {
            buffer.remove_tag(tag, &start, &end);
        }
    }

    pub fn apply(&self, buffer: &sv::Buffer) {
        self.clear(buffer);
        let char_count = buffer.char_count();
        if char_count == 0 || char_count > MAX_MD_STYLE_CHARS {
            return;
        }
        let start = buffer.start_iter();
        let end = buffer.end_iter();
        let text = buffer.text(&start, &end, true);
        let spans = scan_markdown_spans(&text);
        for span in spans {
            let tag = match span.kind {
                MdSpanKind::H1 => &self.h1,
                MdSpanKind::H2 => &self.h2,
                MdSpanKind::H3 => &self.h3,
                MdSpanKind::Bold => &self.bold,
                MdSpanKind::Italic => &self.italic,
                MdSpanKind::Strike => &self.strike,
                MdSpanKind::Code => &self.code,
                MdSpanKind::Link => &self.link,
                MdSpanKind::Marker => &self.marker,
            };
            let s_iter = buffer.iter_at_offset(span.start_char);
            let e_iter = buffer.iter_at_offset(span.end_char);
            buffer.apply_tag(tag, &s_iter, &e_iter);
        }
    }
}

// ---------------------------------------------------------------------------
// Pure-Rust formatting transforms (fully unit-tested)
// ---------------------------------------------------------------------------

/// Wraps or unwraps `text` with `marker` (`**`, `*`, `~~`, or `` ` ``).
/// Preserves outer whitespace and wraps multi-line selections per non-empty line.
/// Returns `(new_text, inner_sel_start_char, inner_sel_end_char)`.
pub fn toggle_inline_wrap(text: &str, marker: &str) -> (String, usize, usize) {
    let m_chars = marker.chars().count();
    if text.is_empty() {
        let mut out = String::with_capacity(marker.len() * 2);
        out.push_str(marker);
        out.push_str(marker);
        return (out, m_chars, m_chars);
    }

    // Multi-line selection: wrap/unwrap each non-empty line independently so Markdown renders!
    if text.contains('\n') {
        let had_trailing_nl = text.ends_with('\n');
        let lines: Vec<String> = text
            .lines()
            .map(|line| {
                let (raw, cr) = match line.strip_suffix('\r') {
                    Some(r) => (r, "\r"),
                    None => (line, ""),
                };
                if raw.trim().is_empty() {
                    return format!("{raw}{cr}");
                }
                let (wrapped, _, _) = toggle_inline_wrap(raw, marker);
                format!("{wrapped}{cr}")
            })
            .collect();
        let mut out = lines.join("\n");
        if had_trailing_nl {
            out.push('\n');
        }
        let total = out.chars().count();
        return (out, 0, total);
    }

    // Preserve accidental leading/trailing spaces outside markers (e.g. " hello " -> " **hello** ").
    let lead_bytes = text.len() - text.trim_start().len();
    let trail_start = text.trim_end().len();
    if lead_bytes >= trail_start {
        // Pure whitespace selection: wrap directly as empty marker pair.
        let mut out = String::with_capacity(marker.len() * 2);
        out.push_str(marker);
        out.push_str(marker);
        return (out, m_chars, m_chars);
    }
    let lead = &text[..lead_bytes];
    let core = &text[lead_bytes..trail_start];
    let trail = &text[trail_start..];
    let lead_chars = lead.chars().count();

    let already_wrapped = if marker == "*" {
        // Don't mistake **bold** for *italic* unless triple-wrapped (***both***).
        let is_double = core.starts_with("**") && core.ends_with("**") && core.len() >= 4;
        let is_triple = core.starts_with("***") && core.ends_with("***") && core.len() >= 6;
        (core.starts_with('*') && core.ends_with('*') && core.len() >= 2) && (!is_double || is_triple)
    } else {
        core.starts_with(marker) && core.ends_with(marker) && core.len() >= marker.len() * 2
    };

    if already_wrapped {
        let inner = &core[marker.len()..core.len() - marker.len()];
        let inner_chars = inner.chars().count();
        let out = format!("{lead}{inner}{trail}");
        (out, lead_chars, lead_chars + inner_chars)
    } else {
        let core_chars = core.chars().count();
        let out = format!("{lead}{marker}{core}{marker}{trail}");
        (out, lead_chars + m_chars, lead_chars + m_chars + core_chars)
    }
}

/// Strips any leading Markdown heading prefix (`# ` .. `###### `).
fn strip_heading_prefix(line: &str) -> &str {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes)
        && let Some(rest) = line[hashes..].strip_prefix(' ')
    {
        return rest;
    }
    line
}

/// Sets heading level (`1..=3`) or clears heading (`0`) on each line of `text`.
pub fn apply_heading_to_lines(text: &str, level: u8) -> String {
    let prefix = match level {
        1 => "# ",
        2 => "## ",
        3 => "### ",
        _ => "",
    };
    let had_trailing_nl = text.ends_with('\n');
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| {
            let (raw_line, cr) = match line.strip_suffix('\r') {
                Some(r) => (r, "\r"),
                None => (line, ""),
            };
            let clean = strip_heading_prefix(raw_line);
            if !prefix.is_empty() && raw_line.starts_with(prefix) {
                // Clicking the active heading level toggles back to normal text.
                format!("{clean}{cr}")
            } else {
                format!("{prefix}{clean}{cr}")
            }
        })
        .collect();
    if lines.is_empty() && !prefix.is_empty() {
        lines.push(prefix.to_string());
    }
    let mut out = lines.join("\n");
    if had_trailing_nl {
        out.push('\n');
    }
    out
}

/// Formats a validated safe Markdown link `[label](https://...)`.
/// Auto-prefixes `https://` when the user types a bare domain like `progomon.com`.
pub fn format_markdown_link(label: &str, raw_url: &str) -> Result<String, &'static str> {
    let trimmed_url = raw_url.trim();
    if trimmed_url.is_empty() {
        return Err("Enter a web URL (https://...).");
    }
    let candidate = if trimmed_url.contains("://") {
        trimmed_url.to_string()
    } else {
        format!("https://{trimmed_url}")
    };
    let Some(safe_url) = sanitize_web_url(&candidate) else {
        return Err("Only valid http:// or https:// web links are allowed.");
    };
    let clean_label = if label.trim().is_empty() {
        safe_url.clone()
    } else {
        label.trim().replace(']', "\\]")
    };
    Ok(format!("[{clean_label}]({safe_url})"))
}

/// Strips Markdown headings, links (`[text](url)` → `text`), bold, italic, strikethrough,
/// and inline code markers from `text` while keeping all content & Unicode intact.
pub fn clear_formatting(text: &str) -> String {
    let had_trailing_nl = text.ends_with('\n');
    let out_lines: Vec<String> = text
        .lines()
        .map(|line| {
            let (raw, cr) = match line.strip_suffix('\r') {
                Some(r) => (r, "\r"),
                None => (line, ""),
            };
            let no_heading = strip_heading_prefix(raw);
            let no_links = strip_markdown_links(no_heading);
            let cleaned = strip_inline_markers(&no_links);
            format!("{cleaned}{cr}")
        })
        .collect();
    let mut out = out_lines.join("\n");
    if had_trailing_nl {
        out.push('\n');
    }
    out
}

fn strip_markdown_links(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        if let Some(rel_open) = line[i..].find('[') {
            let open = i + rel_open;
            out.push_str(&line[i..open]);
            if let Some((label, url_end)) = parse_md_link_at(line, open) {
                let _ = sanitize_web_url(label_url_slice(line, open));
                out.push_str(label);
                i = url_end;
                continue;
            } else {
                out.push('[');
                i = open + 1;
            }
        } else {
            out.push_str(&line[i..]);
            break;
        }
    }
    out
}

fn strip_inline_markers(line: &str) -> String {
    let mut s = line.to_string();
    for marker in ["***", "___", "**", "__", "~~", "`", "*"] {
        s = unwrap_marker_pairs(&s, marker);
    }
    s
}

fn unwrap_marker_pairs(line: &str, marker: &str) -> String {
    let mlen = marker.len();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        if line[i..].starts_with(marker)
            && let Some(rel_end) = line[i + mlen..].find(marker)
            && rel_end > 0
        {
            let content = &line[i + mlen..i + mlen + rel_end];
            if !content.contains('\n') {
                out.push_str(content);
                i = i + mlen + rel_end + mlen;
                continue;
            }
        }
        let Some(ch) = line[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Parses `[label](url)` starting at byte index `open` (where `line[open..]` begins with `[`).
/// Returns `(label_slice, byte_index_after_closing_paren)`.
fn parse_md_link_at(line: &str, open: usize) -> Option<(&str, usize)> {
    let rest = line.get(open..)?;
    if !rest.starts_with('[') {
        return None;
    }
    let close_bracket = rest[1..].find(']')? + 1;
    let label = &rest[1..close_bracket];
    if label.is_empty() {
        return None;
    }
    let after_bracket = rest.get(close_bracket + 1..)?;
    if !after_bracket.starts_with('(') {
        return None;
    }
    let close_paren = after_bracket[1..].find(')')? + 1;
    let url = &after_bracket[1..close_paren];
    sanitize_web_url(url)?;
    let end_byte = open + close_bracket + 1 + close_paren + 1;
    Some((label, end_byte))
}

fn label_url_slice(line: &str, open: usize) -> &str {
    let Some(rest) = line.get(open..) else {
        return "";
    };
    let Some(cb) = rest[1..].find(']').map(|i| i + 1) else {
        return "";
    };
    let Some(after) = rest.get(cb + 2..) else {
        return "";
    };
    let Some(cp) = after.find(')') else {
        return "";
    };
    &after[..cp]
}

/// Extracts a safe `http://` / `https://` URL when `cursor_col` sits anywhere inside a
/// `[label](url)` Markdown link on `line` (including over the label text itself).
pub fn extract_markdown_link_url(line: &str, cursor_col: usize) -> Option<String> {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let cursor_byte = chars
        .get(cursor_col)
        .map(|(i, _)| *i)
        .unwrap_or(line.len());

    let mut i = 0;
    while i < line.len() {
        let Some(rel_open) = line[i..].find('[') else {
            break;
        };
        let open = i + rel_open;
        if let Some((_label, end_byte)) = parse_md_link_at(line, open) {
            if cursor_byte >= open && cursor_byte <= end_byte {
                return sanitize_web_url(label_url_slice(line, open));
            }
            i = end_byte;
        } else {
            i = open + 1;
        }
    }
    None
}

/// Scans `text` in a single fast pass and returns char-indexed style spans for `GtkTextTag`.
pub fn scan_markdown_spans(text: &str) -> Vec<MdSpan> {
    let mut spans = Vec::new();
    let mut line_start_char: i32 = 0;

    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let line_chars = raw_line.chars().count() as i32;
        let content_chars = line.chars().count() as i32;

        // 1) Headings (# / ## / ###)
        let hashes = line.bytes().take_while(|&b| b == b'#').count();
        let body_byte_start = if (1..=3).contains(&hashes) && line[hashes..].starts_with(' ') {
            let marker_chars = (hashes + 1) as i32;
            let kind = match hashes {
                1 => MdSpanKind::H1,
                2 => MdSpanKind::H2,
                _ => MdSpanKind::H3,
            };
            spans.push(MdSpan {
                kind: MdSpanKind::Marker,
                start_char: line_start_char,
                end_char: line_start_char + marker_chars,
            });
            spans.push(MdSpan {
                kind,
                start_char: line_start_char,
                end_char: line_start_char + content_chars,
            });
            hashes + 1
        } else {
            0
        };

        // 2) Inline spans (links, bare URLs, code, bold, italic, strike)
        scan_inline_line(
            &line[body_byte_start..],
            line_start_char + line[..body_byte_start].chars().count() as i32,
            &mut spans,
        );

        line_start_char += line_chars + 1; // +1 for '\n'
    }

    spans
}

fn scan_inline_line(line: &str, base_char: i32, spans: &mut Vec<MdSpan>) {
    // Build byte -> char offset map for this line once for O(1) Unicode-safe offsets.
    let byte_to_char = |b: usize| -> i32 { base_char + line[..b].chars().count() as i32 };

    let mut i = 0;
    let bytes = line.as_bytes();
    while i < line.len() {
        // Inline code: `...`
        if bytes[i] == b'`'
            && let Some(rel_end) = line[i + 1..].find('`')
            && rel_end > 0
        {
            let close = i + 1 + rel_end;
            let s = byte_to_char(i);
            let e = byte_to_char(close + 1);
            spans.push(MdSpan {
                kind: MdSpanKind::Marker,
                start_char: s,
                end_char: s + 1,
            });
            spans.push(MdSpan {
                kind: MdSpanKind::Code,
                start_char: s + 1,
                end_char: e - 1,
            });
            spans.push(MdSpan {
                kind: MdSpanKind::Marker,
                start_char: e - 1,
                end_char: e,
            });
            i = close + 1;
            continue;
        }

        // Markdown link: [label](https://...)
        if bytes[i] == b'['
            && let Some((label, end_byte)) = parse_md_link_at(line, i)
        {
            let open_c = byte_to_char(i);
            let label_end_c = open_c + 1 + label.chars().count() as i32;
            let end_c = byte_to_char(end_byte);
            spans.push(MdSpan {
                kind: MdSpanKind::Marker,
                start_char: open_c,
                end_char: open_c + 1,
            });
            spans.push(MdSpan {
                kind: MdSpanKind::Link,
                start_char: open_c + 1,
                end_char: label_end_c,
            });
            spans.push(MdSpan {
                kind: MdSpanKind::Marker,
                start_char: label_end_c,
                end_char: end_c,
            });
            i = end_byte;
            continue;
        }

        // Bare http:// or https:// URL
        if (line[i..].starts_with("https://") || line[i..].starts_with("http://"))
            && (i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'(')
        {
            let end_rel = line[i..]
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '"' | '\''))
                .unwrap_or(line.len() - i);
            let candidate = &line[i..i + end_rel];
            if sanitize_web_url(candidate).is_some() {
                spans.push(MdSpan {
                    kind: MdSpanKind::Link,
                    start_char: byte_to_char(i),
                    end_char: byte_to_char(i + end_rel),
                });
                i += end_rel;
                continue;
            }
        }

        // Bold + Italic: ***text***
        if line[i..].starts_with("***")
            && let Some(rel_end) = line[i + 3..].find("***")
            && rel_end > 0
        {
            let close = i + 3 + rel_end;
            let s = byte_to_char(i);
            let e = byte_to_char(close + 3);
            spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: s, end_char: s + 3 });
            spans.push(MdSpan { kind: MdSpanKind::Bold, start_char: s + 3, end_char: e - 3 });
            spans.push(MdSpan { kind: MdSpanKind::Italic, start_char: s + 3, end_char: e - 3 });
            spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: e - 3, end_char: e });
            i = close + 3;
            continue;
        }

        // Bold: **text** (also hides empty `****` inserted when clicking B with no selection)
        if line[i..].starts_with("**") {
            if line[i..].starts_with("****") && !line[i..].starts_with("*****") {
                let s = byte_to_char(i);
                spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: s, end_char: s + 4 });
                i += 4;
                continue;
            }
            if let Some(rel_end) = line[i + 2..].find("**")
                && rel_end > 0
            {
                let close = i + 2 + rel_end;
                let s = byte_to_char(i);
                let e = byte_to_char(close + 2);
                spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: s, end_char: s + 2 });
                spans.push(MdSpan { kind: MdSpanKind::Bold, start_char: s + 2, end_char: e - 2 });
                spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: e - 2, end_char: e });
                i = close + 2;
                continue;
            }
            // Empty italic `**` (only when there is no matching closing `**` later on the line)
            if !line[i..].starts_with("***") {
                let s = byte_to_char(i);
                spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: s, end_char: s + 2 });
                i += 2;
                continue;
            }
        }

        // Strikethrough: ~~text~~
        if line[i..].starts_with("~~")
            && let Some(rel_end) = line[i + 2..].find("~~")
            && rel_end > 0
        {
            let close = i + 2 + rel_end;
            let s = byte_to_char(i);
            let e = byte_to_char(close + 2);
            spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: s, end_char: s + 2 });
            spans.push(MdSpan { kind: MdSpanKind::Strike, start_char: s + 2, end_char: e - 2 });
            spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: e - 2, end_char: e });
            i = close + 2;
            continue;
        }

        // Italic: *text* (avoid matching ** or empty/space-bounded list bullets "* item")
        if bytes[i] == b'*'
            && !line[i..].starts_with("**")
            && line.get(i + 1..).is_some_and(|r| !r.starts_with(char::is_whitespace))
            && let Some(rel_end) = line[i + 1..].find('*')
            && rel_end > 0
            && !line[i + 1 + rel_end..].starts_with("**")
        {
            let inner = &line[i + 1..i + 1 + rel_end];
            if !inner.ends_with(char::is_whitespace) {
                let close = i + 1 + rel_end;
                let s = byte_to_char(i);
                let e = byte_to_char(close + 1);
                spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: s, end_char: s + 1 });
                spans.push(MdSpan { kind: MdSpanKind::Italic, start_char: s + 1, end_char: e - 1 });
                spans.push(MdSpan { kind: MdSpanKind::Marker, start_char: e - 1, end_char: e });
                i = close + 1;
                continue;
            }
        }

        let Some(ch) = line[i..].chars().next() else {
            break;
        };
        i += ch.len_utf8();
    }
}

// ---------------------------------------------------------------------------
// Buffer mutation helpers (full Undo/Redo support via user actions)
// ---------------------------------------------------------------------------

/// Finds an enclosing `marker` pair on the same line around a selection or cursor
/// using left-to-right parsing so `**a** normal **b**` never produces a false match.
/// Returns `(open_char_offset, close_end_char_offset)` if found.
fn find_enclosing_marker_on_line(
    line: &str,
    line_start_char: i32,
    sel_start_col: usize,
    sel_end_col: usize,
    marker: &str,
) -> Option<(i32, i32)> {
    let m_chars = marker.chars().count();
    let line_chars: Vec<char> = line.chars().collect();
    if sel_end_col > line_chars.len() || sel_start_col > sel_end_col {
        return None;
    }

    // Exact check for empty italic pair `*|*` (`**` with cursor right between the two `*`).
    if marker == "*"
        && sel_start_col == sel_end_col
        && sel_start_col >= 1
        && sel_start_col < line_chars.len()
        && line_chars[sel_start_col - 1] == '*'
        && line_chars[sel_start_col] == '*'
        && !(sel_start_col >= 2 && line_chars[sel_start_col - 2] == '*')
        && !(sel_start_col + 1 < line_chars.len() && line_chars[sel_start_col + 1] == '*')
    {
        return Some((
            line_start_char + (sel_start_col - 1) as i32,
            line_start_char + (sel_start_col + 1) as i32,
        ));
    }

    // Exact check for empty bold pair `**|**` (`****` with cursor right in the middle).
    if marker == "**"
        && sel_start_col == sel_end_col
        && sel_start_col >= 2
        && sel_start_col + 2 <= line_chars.len()
        && line_chars[sel_start_col - 2..sel_start_col + 2] == ['*', '*', '*', '*']
    {
        return Some((
            line_start_char + (sel_start_col - 2) as i32,
            line_start_char + (sel_start_col + 2) as i32,
        ));
    }

    // Left-to-right exact span lookup via `scan_markdown_spans` (handles **a** b **c** and ***both***!).
    let target_kind = match marker {
        "**" => MdSpanKind::Bold,
        "*" => MdSpanKind::Italic,
        "~~" => MdSpanKind::Strike,
        "`" => MdSpanKind::Code,
        _ => return None,
    };
    let spans = scan_markdown_spans(line);
    for span in spans {
        if span.kind != target_kind {
            continue;
        }
        let inner_s = span.start_char as usize;
        let inner_e = span.end_char as usize;
        // Exact match on non-empty span (either cursor inside/at end, or selection inside inner text).
        if sel_start_col >= inner_s && sel_end_col <= inner_e {
            // For `***both***`, adjust outer bounds by the exact marker length (`**` vs `*`).
            let outer_s = inner_s.saturating_sub(m_chars);
            let outer_e = inner_e + m_chars;
            if outer_e <= line_chars.len() {
                return Some((
                    line_start_char + outer_s as i32,
                    line_start_char + outer_e as i32,
                ));
            }
        }
    }

    None
}

/// Toggles Bold (`**`) or Italic (`*`) cleanly on a `NoteTab`:
/// - With NO selection and NOT inside an existing span: toggles `pending_bold` / `pending_italic`
///   without inserting ANY stray `*` characters into the buffer!
/// - With a selection, or inside an existing styled span: wraps, unwraps, or exits cleanly.
pub fn toggle_inline_on_tab(tab: &crate::tab::NoteTab, marker: &str) {
    let buffer = &tab.buffer;
    if !buffer.has_selection() {
        let cur = buffer.iter_at_mark(&buffer.get_insert());
        let in_span = buffer
            .iter_at_line(cur.line())
            .is_some_and(|line_start| {
                let mut line_end = line_start;
                if !line_end.ends_line() {
                    line_end.forward_to_line_end();
                }
                let line_text = buffer.text(&line_start, &line_end, true);
                let col = cur.line_offset().max(0) as usize;
                find_enclosing_marker_on_line(&line_text, line_start.offset(), col, col, marker)
                    .is_some()
            });
        if !in_span {
            match marker {
                "**" => {
                    tab.pending_bold.set(!tab.pending_bold.get());
                    return;
                }
                "*" => {
                    tab.pending_italic.set(!tab.pending_italic.get());
                    return;
                }
                _ => {}
            }
        }
    }
    // Clear pending flags when applying/unwrapping actual text.
    tab.pending_bold.set(false);
    tab.pending_italic.set(false);
    toggle_inline_on_buffer(buffer, marker);
}

/// Toggles an inline Markdown wrapper (`**`, `*`, `~~`, `` ` ``) around the active selection
/// or cursor — cleanly handles empty pairs, end-of-span exit, and unwrapping hidden markers.
pub fn toggle_inline_on_buffer(buffer: &sv::Buffer, marker: &str) {
    let (mut start, mut end) = buffer.selection_bounds().unwrap_or_else(|| {
        let cur = buffer.iter_at_mark(&buffer.get_insert());
        (cur, cur)
    });
    let m_chars = marker.chars().count() as i32;

    if start.line() == end.line()
        && let Some(line_start) = buffer.iter_at_line(start.line())
    {
        let mut line_end = line_start;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let line_text = buffer.text(&line_start, &line_end, true).to_string();
        let sel_s_col = start.line_offset().max(0) as usize;
        let sel_e_col = end.line_offset().max(0) as usize;
        if let Some((open_off, close_end_off)) =
            find_enclosing_marker_on_line(&line_text, line_start.offset(), sel_s_col, sel_e_col, marker)
        {
            let had_selection = start.offset() != end.offset();
            let inner_len = (close_end_off - open_off) - 2 * m_chars;

            // Flow 1: Cursor at the very END of styled text (*hello|*) -> exit past closing marker!
            // Keeps the word styled and lets the next characters typed be normal.
            if !had_selection && inner_len > 0 && start.offset() == close_end_off - m_chars {
                let after_close = buffer.iter_at_offset(close_end_off);
                buffer.place_cursor(&after_close);
                return;
            }

            // Flow 2: Remove closing marker FIRST, then re-fetch opening TextIters so GTK4
            // NEVER uses invalidated TextIters!
            let orig_cursor_off = start.offset() - m_chars;
            let close_start_off = close_end_off - m_chars;

            buffer.begin_user_action();
            let mut close_s = buffer.iter_at_offset(close_start_off);
            let mut close_e = buffer.iter_at_offset(close_end_off);
            buffer.delete(&mut close_s, &mut close_e);
            // Re-fetch fresh TextIters after modifying the buffer!
            let mut open_s = buffer.iter_at_offset(open_off);
            let mut open_e = buffer.iter_at_offset(open_off + m_chars);
            buffer.delete(&mut open_s, &mut open_e);
            buffer.end_user_action();

            if had_selection {
                let ns = buffer.iter_at_offset(open_off);
                let ne = buffer.iter_at_offset(open_off + inner_len);
                buffer.select_range(&ns, &ne);
            } else {
                let clamped = orig_cursor_off.clamp(open_off, open_off + inner_len);
                let cur = buffer.iter_at_offset(clamped);
                buffer.place_cursor(&cur);
            }
            return;
        }
    }

    let start_offset = start.offset();
    let selected = buffer.text(&start, &end, true).to_string();
    let (replacement, sel_s, sel_e) = toggle_inline_wrap(&selected, marker);

    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    let mut insert_at = buffer.iter_at_offset(start_offset);
    buffer.insert(&mut insert_at, &replacement);
    buffer.end_user_action();

    let new_s = buffer.iter_at_offset(start_offset + sel_s as i32);
    let new_e = buffer.iter_at_offset(start_offset + sel_e as i32);
    buffer.select_range(&new_s, &new_e);
}

/// Applies heading level (`1`, `2`, `3`, or `0` to clear) to the selected lines or current line.
pub fn set_heading_on_buffer(buffer: &sv::Buffer, level: u8) {
    let (mut start, mut end) = line_bounds_for_selection(buffer);
    let text = buffer.text(&start, &end, true).to_string();
    let updated = apply_heading_to_lines(&text, level);
    let start_offset = start.offset();
    let updated_chars = updated.chars().count() as i32;

    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    let mut insert_at = buffer.iter_at_offset(start_offset);
    buffer.insert(&mut insert_at, &updated);
    buffer.end_user_action();

    let cur = buffer.iter_at_offset(start_offset + updated_chars);
    buffer.place_cursor(&cur);
}

/// Clears Markdown headings, links, bold, italic, strikethrough, and inline code from selection
/// (or current line if nothing is selected), including adjacent hidden markers!
pub fn clear_formatting_on_buffer(buffer: &sv::Buffer) {
    let (mut start, mut end) = if let Some((s, e)) = buffer.selection_bounds() {
        let mut s_off = s.offset();
        let mut e_off = e.offset();
        // Expand across any hidden inline markers sitting immediately around the selection.
        if s.line() == e.line()
            && let Some(line_start) = buffer.iter_at_line(s.line())
        {
            let mut line_end = line_start;
            if !line_end.ends_line() {
                line_end.forward_to_line_end();
            }
            let line_text = buffer.text(&line_start, &line_end, true).to_string();
            let line_chars: Vec<char> = line_text.chars().collect();
            let mut sc = s.line_offset().max(0) as usize;
            let mut ec = e.line_offset().max(0) as usize;
            while sc > 0 && matches!(line_chars.get(sc - 1), Some('*' | '~' | '`')) {
                sc -= 1;
            }
            while ec < line_chars.len() && matches!(line_chars.get(ec), Some('*' | '~' | '`')) {
                ec += 1;
            }
            s_off = line_start.offset() + sc as i32;
            e_off = line_start.offset() + ec as i32;
            // Also include leading hidden heading prefix (`# `, `## `, `### `) on this line.
            let stripped = strip_heading_prefix(&line_text);
            let h_len = line_text.len() - stripped.len();
            if h_len > 0 && sc <= h_len {
                s_off = line_start.offset();
            }
        }
        (buffer.iter_at_offset(s_off), buffer.iter_at_offset(e_off))
    } else {
        line_bounds_for_selection(buffer)
    };
    let text = buffer.text(&start, &end, true).to_string();
    let cleaned = clear_formatting(&text);
    if cleaned == text {
        return;
    }
    let start_offset = start.offset();
    let cleaned_chars = cleaned.chars().count() as i32;

    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    let mut insert_at = buffer.iter_at_offset(start_offset);
    buffer.insert(&mut insert_at, &cleaned);
    buffer.end_user_action();

    let new_s = buffer.iter_at_offset(start_offset);
    let new_e = buffer.iter_at_offset(start_offset + cleaned_chars);
    buffer.select_range(&new_s, &new_e);
}

fn line_bounds_for_selection(buffer: &sv::Buffer) -> (gtk4::TextIter, gtk4::TextIter) {
    let (s, e) = buffer.selection_bounds().unwrap_or_else(|| {
        let cur = buffer.iter_at_mark(&buffer.get_insert());
        (cur, cur)
    });
    let line_start = buffer.iter_at_line(s.line()).unwrap_or(s);
    let mut line_end = buffer.iter_at_line(e.line()).unwrap_or(e);
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    (line_start, line_end)
}

/// Opens a clean dialog to insert or wrap a Markdown link `[label](https://...)`.
pub fn show_insert_link_dialog(state: &Rc<WindowState>) {
    let Some(tab) = state.active_tab() else {
        return;
    };
    if tab.is_readonly.get() {
        state.show_toast("Note is read-only.");
        return;
    }
    let prefill_label = tab
        .buffer
        .selection_bounds()
        .map(|(s, e)| tab.buffer.text(&s, &e, true).to_string())
        .unwrap_or_default();

    let dialog = adw::AlertDialog::builder()
        .heading("Insert Link")
        .body("Adds a clean clickable link. Click the link (or press Ctrl+Shift+U) to open it in your browser.")
        .build();

    let box_inputs = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    let label_entry = gtk4::Entry::builder()
        .placeholder_text("Link text (e.g. Progomon)")
        .text(&prefill_label)
        .build();
    let url_entry = gtk4::Entry::builder()
        .placeholder_text("https://example.com")
        .activates_default(true)
        .build();
    box_inputs.append(&label_entry);
    box_inputs.append(&url_entry);
    dialog.set_extra_child(Some(&box_inputs));

    dialog.add_response("cancel", "Cancel");
    dialog.add_response("insert", "Insert Link");
    dialog.set_response_appearance("insert", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("insert"));
    dialog.set_close_response("cancel");

    let s = Rc::downgrade(state);
    let tab_id = tab.id;
    dialog.connect_response(None, move |_, resp| {
        if resp != "insert" {
            return;
        }
        let Some(state) = s.upgrade() else {
            return;
        };
        let Some(tab) = state.tab_by_id(tab_id) else {
            return;
        };
        match format_markdown_link(&label_entry.text(), &url_entry.text()) {
            Ok(md_link) => {
                let (mut start, mut end) = tab.buffer.selection_bounds().unwrap_or_else(|| {
                    let cur = tab.buffer.iter_at_mark(&tab.buffer.get_insert());
                    (cur, cur)
                });
                let start_offset = start.offset();
                tab.buffer.begin_user_action();
                tab.buffer.delete(&mut start, &mut end);
                let mut insert_at = tab.buffer.iter_at_offset(start_offset);
                tab.buffer.insert(&mut insert_at, &md_link);
                tab.buffer.end_user_action();
                tab.view.grab_focus();
            }
            Err(msg) => state.show_toast(msg),
        }
    });
    dialog.present(Some(&state.window));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_enclosing_hidden_markers_around_selection_and_cursor() {
        // Bold selection inside hidden **...**
        assert_eq!(
            find_enclosing_marker_on_line("**hello**", 10, 2, 7, "**"),
            Some((10, 19))
        );
        // Italic cursor inside *world*
        assert_eq!(
            find_enclosing_marker_on_line("hi *world*", 0, 6, 6, "*"),
            Some((3, 10))
        );
        // Italic must NOT misread **bold** as italic
        assert_eq!(
            find_enclosing_marker_on_line("**bold**", 0, 4, 4, "*"),
            None
        );
        // Triple ***both*** matches italic AND bold cleanly
        assert_eq!(
            find_enclosing_marker_on_line("***both***", 0, 3, 7, "*"),
            Some((2, 8))
        );
        assert_eq!(
            find_enclosing_marker_on_line("***both***", 0, 3, 7, "**"),
            Some((1, 9))
        );
        // Empty italic `*|*` and empty bold `**|**` are detected cleanly so clicking twice deletes them!
        assert_eq!(find_enclosing_marker_on_line("**", 0, 1, 1, "*"), Some((0, 2)));
        assert_eq!(find_enclosing_marker_on_line("****", 0, 2, 2, "**"), Some((0, 4)));
        // Empty bold/italic markers are also marked hidden by the scanner
        let empty_i = scan_markdown_spans("**");
        assert!(empty_i.iter().any(|s| s.kind == MdSpanKind::Marker && s.start_char == 0 && s.end_char == 2));
        let empty_b = scan_markdown_spans("****");
        assert!(empty_b.iter().any(|s| s.kind == MdSpanKind::Marker && s.start_char == 0 && s.end_char == 4));
        // Text between two separate bold words must NOT falsely match as bold!
        assert_eq!(find_enclosing_marker_on_line("**a** normal **b**", 0, 6, 12, "**"), None);
        // Partial selection inside a bold word matches and unwraps cleanly
        assert_eq!(find_enclosing_marker_on_line("**hello**", 0, 3, 6, "**"), Some((0, 9)));
    }

    #[test]
    fn toggle_bold_and_italic_wrap_and_unwrap() {
        assert_eq!(toggle_inline_wrap("hello", "**"), ("**hello**".into(), 2, 7));
        assert_eq!(toggle_inline_wrap("**hello**", "**"), ("hello".into(), 0, 5));
        assert_eq!(toggle_inline_wrap("", "**"), ("****".into(), 2, 2));
        // Preserves outer spaces cleanly when wrapping/unwrapping
        assert_eq!(toggle_inline_wrap(" hello ", "**"), (" **hello** ".into(), 3, 8));
        assert_eq!(toggle_inline_wrap(" **hello** ", "**"), (" hello ".into(), 1, 6));
        // Multi-line selection wraps/unwraps each line independently
        assert_eq!(
            toggle_inline_wrap("line 1\nline 2", "**").0,
            "**line 1**\n**line 2**"
        );
        assert_eq!(
            toggle_inline_wrap("**line 1**\n**line 2**", "**").0,
            "line 1\nline 2"
        );

        // Italic wraps even bold text without misreading ** as *
        assert_eq!(toggle_inline_wrap("**hi**", "*"), ("***hi***".into(), 1, 7));
        assert_eq!(toggle_inline_wrap("***hi***", "*"), ("**hi**".into(), 0, 6));
        assert_eq!(toggle_inline_wrap("*hi*", "*"), ("hi".into(), 0, 2));
    }

    #[test]
    fn heading_levels_toggle_and_replace() {
        assert_eq!(apply_heading_to_lines("Title", 1), "# Title");
        assert_eq!(apply_heading_to_lines("# Title", 1), "Title");
        assert_eq!(apply_heading_to_lines("# Title", 2), "## Title");
        assert_eq!(apply_heading_to_lines("## Title", 0), "Title");
        assert_eq!(apply_heading_to_lines("Line 1\nLine 2", 3), "### Line 1\n### Line 2");
    }

    #[test]
    fn markdown_link_validation_and_extraction() {
        assert_eq!(
            format_markdown_link("Progomon", "progomon.com"),
            Ok("[Progomon](https://progomon.com)".to_string())
        );
        assert_eq!(
            format_markdown_link("", "https://example.com"),
            Ok("[https://example.com](https://example.com)".to_string())
        );
        assert!(format_markdown_link("bad", "javascript:alert(1)").is_err());

        let line = "Read [Surface Pro](https://example.com/pro) later";
        assert_eq!(
            extract_markdown_link_url(line, 8),
            Some("https://example.com/pro".to_string())
        );
        assert_eq!(extract_markdown_link_url(line, 1), None);
    }

    #[test]
    fn clear_formatting_preserves_unicode() {
        let input = "# শীর্ষক - বাংলা\n**Stuff** and *italic* and [Link](https://progomon.com) `code` ~~old~~\n";
        let cleaned = clear_formatting(input);
        assert_eq!(
            cleaned,
            "শীর্ষক - বাংলা\nStuff and italic and Link code old\n"
        );
    }

    #[test]
    fn scanner_finds_headings_inline_styles_and_links() {
        let sample = "# Top\n**Bold** *italic* [Read](https://example.com) `fn()`\n";
        let spans = scan_markdown_spans(sample);
        assert!(spans.iter().any(|s| s.kind == MdSpanKind::H1));
        assert!(spans.iter().any(|s| s.kind == MdSpanKind::Bold));
        assert!(spans.iter().any(|s| s.kind == MdSpanKind::Italic));
        assert!(spans.iter().any(|s| s.kind == MdSpanKind::Link));
        assert!(spans.iter().any(|s| s.kind == MdSpanKind::Code));
    }
}
