//! Pure-Rust Unicode-safe Find & Replace (with optional PCRE2 regex via GLib) and cross-note search.

use gtk4::glib;

/// Search matching options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
}

/// A single matching line snippet inside a note for Search Across All Notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSearchHit {
    pub note_id: i64,
    pub title: String,
    pub line_number: usize,
    pub line_preview: String,
    pub char_offset: usize,
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn compile_regex(query: &str, opts: SearchOptions) -> Result<glib::Regex, String> {
    let pattern = if opts.whole_word {
        format!(r"\b(?:{query})\b")
    } else {
        query.to_string()
    };
    let mut flags = glib::RegexCompileFlags::MULTILINE;
    if !opts.case_sensitive {
        flags |= glib::RegexCompileFlags::CASELESS;
    }
    glib::Regex::new(&pattern, flags, glib::RegexMatchFlags::DEFAULT)
        .map_err(|e| format!("Invalid regex: {}", e.message()))?
        .ok_or_else(|| "Invalid regex pattern.".to_string())
}

fn byte_to_char_offset(text: &str, byte_idx: usize) -> usize {
    text[..byte_idx.min(text.len())].chars().count()
}

fn find_all_regex(text: &str, query: &str, opts: SearchOptions) -> Result<Vec<(usize, usize)>, String> {
    let regex = compile_regex(query, opts)?;
    let gtext = glib::GString::from(text);
    let mut matches = Vec::new();
    let mut start_byte: usize = 0;

    while start_byte <= text.len() {
        let matched = regex.match_full(
            gtext.as_gstr(),
            start_byte as i32,
            glib::RegexMatchFlags::DEFAULT,
        );
        let Ok(info) = matched else {
            break;
        };
        if !info.matches() {
            break;
        }
        let Some((b_start, b_end)) = info.fetch_pos(0) else {
            break;
        };
        if b_start < 0 || b_end < 0 {
            break;
        }
        let bs = b_start as usize;
        let be = b_end as usize;
        matches.push((byte_to_char_offset(text, bs), byte_to_char_offset(text, be)));
        if be == bs {
            // Avoid infinite loop on zero-width regex matches.
            if be >= text.len() {
                break;
            }
            let step = text[be..].chars().next().map_or(1, char::len_utf8);
            start_byte = be + step;
        } else {
            start_byte = be;
        }
    }
    Ok(matches)
}

fn fold_text_with_map(text: &str, case_sensitive: bool) -> (String, Vec<usize>) {
    if case_sensitive {
        let map: Vec<usize> = (0..text.chars().count()).collect();
        return (text.to_string(), map);
    }
    let mut folded = String::with_capacity(text.len());
    let mut map = Vec::new();
    for (orig_idx, ch) in text.chars().enumerate() {
        for lower in ch.to_lowercase() {
            folded.push(lower);
            map.push(orig_idx);
        }
    }
    (folded, map)
}

/// Returns all non-overlapping matches as `(start_char_offset, end_char_offset)`.
pub fn find_all_matches(
    text: &str,
    query: &str,
    opts: SearchOptions,
) -> Result<Vec<(usize, usize)>, String> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if opts.use_regex {
        return find_all_regex(text, query, opts);
    }

    let (haystack, char_map) = fold_text_with_map(text, opts.case_sensitive);
    let needle = if opts.case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };
    if needle.is_empty() {
        return Ok(Vec::new());
    }

    let orig_chars: Vec<char> = text.chars().collect();
    let needle_chars = needle.chars().count();
    let mut matches = Vec::new();
    let mut byte_pos = 0;

    while let Some(rel) = haystack[byte_pos..].find(&needle) {
        let start_byte = byte_pos + rel;
        let end_byte = start_byte + needle.len();
        let folded_start_char = haystack[..start_byte].chars().count();
        let folded_end_char = folded_start_char + needle_chars;

        let orig_start = char_map[folded_start_char];
        let orig_end = if folded_end_char < char_map.len() {
            char_map[folded_end_char]
        } else {
            orig_chars.len()
        };

        let boundary_ok = if opts.whole_word {
            let left_ok = orig_start == 0 || !is_word_char(orig_chars[orig_start - 1]);
            let right_ok = orig_end >= orig_chars.len() || !is_word_char(orig_chars[orig_end]);
            left_ok && right_ok
        } else {
            true
        };

        if boundary_ok {
            matches.push((orig_start, orig_end));
            byte_pos = end_byte;
        } else {
            let step = haystack[start_byte..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
            byte_pos = start_byte + step;
        }
    }

    Ok(matches)
}

/// Finds the next or previous match relative to `from_char_offset`, wrapping around the document.
pub fn find_next_match(
    text: &str,
    query: &str,
    from_char_offset: usize,
    opts: SearchOptions,
    forward: bool,
) -> Result<Option<(usize, usize)>, String> {
    let matches = find_all_matches(text, query, opts)?;
    if matches.is_empty() {
        return Ok(None);
    }
    let hit = if forward {
        matches
            .iter()
            .copied()
            .find(|&(start, _)| start >= from_char_offset)
            .or_else(|| matches.first().copied())
    } else {
        matches
            .iter()
            .rev()
            .copied()
            .find(|&(start, _)| start < from_char_offset)
            .or_else(|| matches.last().copied())
    };
    Ok(hit)
}

/// Replaces all occurrences matching `query` + `opts`, returning `(new_text, count)`.
pub fn replace_all_matches(
    text: &str,
    query: &str,
    replacement: &str,
    opts: SearchOptions,
) -> Result<(String, usize), String> {
    let matches = find_all_matches(text, query, opts)?;
    if matches.is_empty() {
        return Ok((text.to_string(), 0));
    }
    if opts.use_regex {
        let regex = compile_regex(query, opts)?;
        let replaced = regex
            .replace(text, 0, replacement, glib::RegexMatchFlags::DEFAULT)
            .map_err(|e| format!("Replace failed: {}", e.message()))?;
        return Ok((replaced.to_string(), matches.len()));
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for &(start, end) in &matches {
        out.extend(&chars[cursor..start]);
        out.push_str(replacement);
        cursor = end;
    }
    out.extend(&chars[cursor..]);
    Ok((out, matches.len()))
}

/// Collects line-level search hits for a single note.
pub fn extract_note_hits(
    note_id: i64,
    title: &str,
    content: &str,
    query: &str,
    case_sensitive: bool,
    max_hits: usize,
) -> Vec<NoteSearchHit> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle = if case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };
    let mut hits = Vec::new();
    let mut char_cursor = 0usize;

    for (line_idx, line) in content.split('\n').enumerate() {
        let hay = if case_sensitive {
            line.to_string()
        } else {
            line.to_lowercase()
        };
        if hay.contains(&needle) {
            let trimmed = line.trim_end_matches('\r').trim();
            let preview: String = trimmed.chars().take(90).collect();
            hits.push(NoteSearchHit {
                note_id,
                title: title.to_string(),
                line_number: line_idx + 1,
                line_preview: preview,
                char_offset: char_cursor,
            });
            if hits.len() >= max_hits {
                break;
            }
        }
        char_cursor += line.chars().count() + 1;
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_case_and_whole_word() {
        let text = "Cat scattered the catnip for my cat.";
        assert_eq!(
            find_all_matches(
                text,
                "cat",
                SearchOptions {
                    case_sensitive: false,
                    whole_word: false,
                    use_regex: false,
                }
            )
            .unwrap()
            .len(),
            4
        );
        assert_eq!(
            find_all_matches(
                text,
                "cat",
                SearchOptions {
                    case_sensitive: false,
                    whole_word: true,
                    use_regex: false,
                }
            )
            .unwrap(),
            vec![(0, 3), (32, 35)]
        );
        assert_eq!(
            find_all_matches(
                text,
                "cat",
                SearchOptions {
                    case_sensitive: true,
                    whole_word: true,
                    use_regex: false,
                }
            )
            .unwrap(),
            vec![(32, 35)]
        );
    }

    #[test]
    fn regex_search_replace_and_invalid_error() {
        let opts = SearchOptions {
            case_sensitive: false,
            whole_word: false,
            use_regex: true,
        };
        let found = find_all_matches("id=12, id=345", r"id=(\d+)", opts).unwrap();
        assert_eq!(found, vec![(0, 5), (7, 13)]);
        let (replaced, count) = replace_all_matches("id=12, id=345", r"id=(\d+)", "#\\1", opts).unwrap();
        assert_eq!(count, 2);
        assert_eq!(replaced, "#12, #345");
        assert!(find_all_matches("abc", r"(unclosed", opts).is_err());
    }

    #[test]
    fn find_next_wraps_both_directions() {
        let text = "one two one two one";
        let opts = SearchOptions::default();
        assert_eq!(find_next_match(text, "one", 0, opts, true).unwrap(), Some((0, 3)));
        assert_eq!(find_next_match(text, "one", 1, opts, true).unwrap(), Some((8, 11)));
        assert_eq!(find_next_match(text, "one", 17, opts, true).unwrap(), Some((0, 3)));
        assert_eq!(find_next_match(text, "one", 0, opts, false).unwrap(), Some((16, 19)));
        assert_eq!(find_next_match(text, "one", 10, opts, false).unwrap(), Some((8, 11)));
    }

    #[test]
    fn replace_all_unicode_safe() {
        let (out, count) = replace_all_matches(
            "আমি বাংলায় লিখি, বাংলা সুন্দর",
            "বাংলা",
            "LxNotepad",
            SearchOptions::default(),
        )
        .unwrap();
        assert_eq!(count, 2);
        assert!(out.contains("LxNotepadয়"));
    }

    #[test]
    fn extract_hits_reports_line_numbers() {
        let hits = extract_note_hits(
            1,
            "My Note",
            "first line\nHello world\nthird\nhello again",
            "hello",
            false,
            10,
        );
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].line_number, 2);
        assert_eq!(hits[1].line_number, 4);
    }
}
