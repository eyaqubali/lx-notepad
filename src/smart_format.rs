//! Pure-Rust plain-text list and formatting utilities.
//!
//! All transformations operate on plain UTF-8 text (no HTML or rich-text markup)
//! and preserve Unicode scripts such as Bengali and Arabic cleanly.

pub const LIST_INDENT: &str = "  ";
pub const HORIZONTAL_DIVIDER: &str = "────────────────────────────────────────";

/// Kind of plain-text list prefix supported by Lx Notepad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Bullet,
    Numbered,
    Checklist,
}

/// Result of pressing Enter inside a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnterAction {
    /// Normal Enter behavior (not inside a list).
    Normal,
    /// Continue the list on the next line with this exact prefix (including indentation).
    Continue(String),
    /// Current list item was empty: erase the prefix from the line start to exit the list.
    ExitList,
}

/// Parsed prefix of a single plain-text list line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedListLine<'a> {
    indent: &'a str,
    marker: &'a str,
    rest: &'a str,
    kind: ListKind,
    number: Option<usize>,
    checked: Option<bool>,
}

fn split_indent(line: &str) -> (&str, &str) {
    let trimmed = line.trim_start_matches([' ', '\t']);
    let indent_len = line.len() - trimmed.len();
    (&line[..indent_len], trimmed)
}

fn parse_list_line(line: &str) -> Option<ParsedListLine<'_>> {
    let (indent, after) = split_indent(line);

    // Checklists first so "- [ ] " isn't swallowed as a plain bullet "- ".
    for (marker, checked) in [
        ("- [ ] ", false),
        ("- [x] ", true),
        ("- [X] ", true),
        ("* [ ] ", false),
        ("* [x] ", true),
        ("* [X] ", true),
        ("☐ ", false),
        ("☑ ", true),
    ] {
        if let Some(rest) = after.strip_prefix(marker) {
            return Some(ParsedListLine {
                indent,
                marker,
                rest,
                kind: ListKind::Checklist,
                number: None,
                checked: Some(checked),
            });
        }
    }

    // Bullet markers.
    for marker in ["• ", "- ", "* "] {
        if let Some(rest) = after.strip_prefix(marker) {
            return Some(ParsedListLine {
                indent,
                marker,
                rest,
                kind: ListKind::Bullet,
                number: None,
                checked: None,
            });
        }
    }

    // Numbered marker: digits followed by ". " or ") ".
    let digit_len = after.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len > 0 {
        let num_str = &after[..digit_len];
        let tail = &after[digit_len..];
        for delim in [". ", ") "] {
            if let Some(rest) = tail.strip_prefix(delim)
                && let Ok(num) = num_str.parse::<usize>()
            {
                let marker_len = digit_len + delim.len();
                return Some(ParsedListLine {
                    indent,
                    marker: &after[..marker_len],
                    rest,
                    kind: ListKind::Numbered,
                    number: Some(num),
                    checked: None,
                });
            }
        }
    }

    None
}

/// Decides what should happen when Enter is pressed with text before/after the cursor on a line.
pub fn handle_enter_on_line(before_cursor: &str, after_cursor: &str) -> EnterAction {
    let Some(parsed) = parse_list_line(before_cursor) else {
        return EnterAction::Normal;
    };

    // Pressing Enter on an empty list item exits the list cleanly.
    if parsed.rest.trim().is_empty() && after_cursor.trim().is_empty() {
        return EnterAction::ExitList;
    }

    let next_prefix = match parsed.kind {
        ListKind::Bullet => format!("{}{}", parsed.indent, parsed.marker),
        ListKind::Checklist => {
            if parsed.marker.starts_with("☐") || parsed.marker.starts_with("☑") {
                format!("{}☐ ", parsed.indent)
            } else if parsed.marker.starts_with('*') {
                format!("{}* [ ] ", parsed.indent)
            } else {
                format!("{}- [ ] ", parsed.indent)
            }
        }
        ListKind::Numbered => {
            let next_num = parsed.number.unwrap_or(1).saturating_add(1);
            let delim = if parsed.marker.ends_with(") ") {
                ") "
            } else {
                ". "
            };
            format!("{}{next_num}{delim}", parsed.indent)
        }
    };

    EnterAction::Continue(next_prefix)
}

/// Strips any recognized list prefix from a line while keeping its indentation.
fn strip_list_prefix(line: &str) -> String {
    match parse_list_line(line) {
        Some(parsed) => format!("{}{}", parsed.indent, parsed.rest),
        None => line.to_string(),
    }
}

/// Toggles a list format (`• `, `1. `, or `☐ `) on one or more lines.
///
/// If every non-empty line already uses `kind`, removes the list prefix instead.
/// Otherwise applies `kind` (converting existing markers cleanly and auto-numbering).
pub fn toggle_list_lines(text: &str, kind: ListKind) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = split_lines_keep_empty(text);
    let non_empty: Vec<&&str> = lines.iter().filter(|l| !l.trim().is_empty()).collect();

    let all_same_kind = !non_empty.is_empty()
        && non_empty
            .iter()
            .all(|l| parse_list_line(l).is_some_and(|p| p.kind == kind));

    let mut counter = 1usize;
    let transformed: Vec<String> = lines
        .into_iter()
        .map(|line| {
            if line.trim().is_empty() {
                return line.to_string();
            }
            if all_same_kind {
                return strip_list_prefix(line);
            }
            let (indent, _) = split_indent(line);
            let stripped = strip_list_prefix(line);
            let body = &stripped[indent.len()..];
            match kind {
                ListKind::Bullet => format!("{indent}• {body}"),
                ListKind::Checklist => format!("{indent}- [ ] {body}"),
                ListKind::Numbered => {
                    let out = format!("{indent}{counter}. {body}");
                    counter += 1;
                    out
                }
            }
        })
        .collect();

    transformed.join(eol)
}

/// Toggles the checked/unchecked state on checklist lines (or turns plain lines into unchecked).
pub fn toggle_checklist_done(text: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let out: Vec<String> = split_lines_keep_empty(text)
        .into_iter()
        .map(|line| match parse_list_line(line) {
            Some(parsed) if parsed.kind == ListKind::Checklist => {
                let checked = parsed.checked.unwrap_or(false);
                let next_marker = if parsed.marker.starts_with('☐') || parsed.marker.starts_with('☑')
                {
                    if checked { "☐ " } else { "☑ " }
                } else if parsed.marker.starts_with('*') {
                    if checked { "* [ ] " } else { "* [x] " }
                } else if checked {
                    "- [ ] "
                } else {
                    "- [x] "
                };
                format!("{}{next_marker}{}", parsed.indent, parsed.rest)
            }
            _ => {
                if line.trim().is_empty() {
                    line.to_string()
                } else {
                    let (indent, _) = split_indent(line);
                    let stripped = strip_list_prefix(line);
                    format!("{indent}- [ ] {}", &stripped[indent.len()..])
                }
            }
        })
        .collect();
    out.join(eol)
}

/// Renumbers consecutive numbered list items in `text` starting from 1 per indentation block.
pub fn renumber_lists(text: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut stack: Vec<(usize, usize, &'static str)> = Vec::new();
    let out: Vec<String> = split_lines_keep_empty(text)
        .into_iter()
        .map(|line| {
            if line.trim().is_empty() {
                stack.clear();
                return line.to_string();
            }
            let Some(parsed) = parse_list_line(line) else {
                stack.clear();
                return line.to_string();
            };
            if parsed.kind != ListKind::Numbered {
                return line.to_string();
            }
            let level = parsed.indent.len();
            let delim = if parsed.marker.ends_with(") ") {
                ") "
            } else {
                ". "
            };
            while stack.last().is_some_and(|(l, _, _)| *l > level) {
                stack.pop();
            }
            let next_num = if let Some(top) = stack.last_mut().filter(|(l, _, _)| *l == level) {
                top.1 += 1;
                top.1
            } else {
                stack.push((level, 1, delim));
                1
            };
            format!("{}{next_num}{delim}{}", parsed.indent, parsed.rest)
        })
        .collect();
    out.join(eol)
}

/// Indents every line in `text` by `LIST_INDENT`.
pub fn indent_lines(text: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    split_lines_keep_empty(text)
        .into_iter()
        .map(|line| format!("{LIST_INDENT}{line}"))
        .collect::<Vec<_>>()
        .join(eol)
}

/// Removes up to one `LIST_INDENT` (or a single tab) from the start of every line.
pub fn outdent_lines(text: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    split_lines_keep_empty(text)
        .into_iter()
        .map(|line| {
            if let Some(rest) = line.strip_prefix(LIST_INDENT) {
                rest.to_string()
            } else if let Some(rest) = line.strip_prefix('\t') {
                rest.to_string()
            } else if let Some(rest) = line.strip_prefix(' ') {
                rest.to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(eol)
}

/// Sorts lines alphabetically (case-insensitive tie-broken by exact Unicode order).
pub fn sort_lines(text: &str, ascending: bool) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<&str> = split_lines_keep_empty(text);
    lines.sort_by(|a, b| {
        let ord = a
            .to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b));
        if ascending { ord } else { ord.reverse() }
    });
    lines.join(eol)
}

/// Removes trailing horizontal whitespace from every line.
pub fn trim_trailing_spaces(text: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    split_lines_keep_empty(text)
        .into_iter()
        .map(|l| l.trim_end_matches([' ', '\t']))
        .collect::<Vec<_>>()
        .join(eol)
}

/// Removes blank/whitespace-only lines.
pub fn remove_blank_lines(text: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    split_lines_keep_empty(text)
        .into_iter()
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join(eol)
}

/// Converts text to Title Case cleanly across Unicode words.
pub fn to_title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start_of_word = true;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            if start_of_word {
                for upper in ch.to_uppercase() {
                    out.push(upper);
                }
                start_of_word = false;
            } else {
                for lower in ch.to_lowercase() {
                    out.push(lower);
                }
            }
        } else {
            out.push(ch);
            start_of_word = true;
        }
    }
    out
}

/// Returns true if a line starts with a recognized list marker (used for smart Tab indent).
pub fn is_list_line(line: &str) -> bool {
    parse_list_line(line).is_some()
}

fn split_lines_keep_empty(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return vec![""];
    }
    text.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_continuation_and_exit() {
        assert_eq!(
            handle_enter_on_line("- Buy milk", ""),
            EnterAction::Continue("- ".to_string())
        );
        assert_eq!(
            handle_enter_on_line("  • Nested", ""),
            EnterAction::Continue("  • ".to_string())
        );
        assert_eq!(
            handle_enter_on_line("3. Third item", ""),
            EnterAction::Continue("4. ".to_string())
        );
        assert_eq!(
            handle_enter_on_line("  9) Nine", ""),
            EnterAction::Continue("  10) ".to_string())
        );
        assert_eq!(
            handle_enter_on_line("- [x] Done task", ""),
            EnterAction::Continue("- [ ] ".to_string())
        );
        assert_eq!(
            handle_enter_on_line("☐ Unicode todo", ""),
            EnterAction::Continue("☐ ".to_string())
        );
        assert_eq!(handle_enter_on_line("- ", ""), EnterAction::ExitList);
        assert_eq!(handle_enter_on_line("  2. ", ""), EnterAction::ExitList);
        assert_eq!(handle_enter_on_line("- [ ] ", ""), EnterAction::ExitList);
        assert_eq!(handle_enter_on_line("Plain line", ""), EnterAction::Normal);
    }

    #[test]
    fn toggle_bullet_numbered_and_checklist() {
        let src = "Alpha\nBeta\n\nGamma";
        let bullets = toggle_list_lines(src, ListKind::Bullet);
        assert_eq!(bullets, "• Alpha\n• Beta\n\n• Gamma");
        assert_eq!(toggle_list_lines(&bullets, ListKind::Bullet), src);

        let numbered = toggle_list_lines(&bullets, ListKind::Numbered);
        assert_eq!(numbered, "1. Alpha\n2. Beta\n\n3. Gamma");

        let checks = toggle_list_lines(src, ListKind::Checklist);
        assert_eq!(checks, "- [ ] Alpha\n- [ ] Beta\n\n- [ ] Gamma");
        assert_eq!(
            toggle_checklist_done(&checks),
            "- [x] Alpha\n- [x] Beta\n\n- [x] Gamma"
        );
    }

    #[test]
    fn renumber_nested_lists() {
        let messy = "5. First\n9. Second\n  4. Sub A\n  7. Sub B\n2. Third";
        assert_eq!(
            renumber_lists(messy),
            "1. First\n2. Second\n  1. Sub A\n  2. Sub B\n3. Third"
        );
    }

    #[test]
    fn indent_outdent_sort_and_cleanup() {
        assert_eq!(indent_lines("a\nb"), "  a\n  b");
        assert_eq!(outdent_lines("  a\n b\nc"), "a\nb\nc");
        assert_eq!(sort_lines("cherry\nApple\nbanana", true), "Apple\nbanana\ncherry");
        assert_eq!(
            trim_trailing_spaces("hi   \nbye\t\nok"),
            "hi\nbye\nok"
        );
        assert_eq!(remove_blank_lines("a\n\n   \nb"), "a\nb");
    }

    #[test]
    fn unicode_title_case_and_lists() {
        assert_eq!(to_title_case("hello world from lx notepad"), "Hello World From Lx Notepad");
        let bn = "আমি\nতুমি";
        assert_eq!(toggle_list_lines(bn, ListKind::Bullet), "• আমি\n• তুমি");
        let ar = "واحد\nاثنان";
        assert_eq!(toggle_list_lines(ar, ListKind::Numbered), "1. واحد\n2. اثنان");
    }
}
