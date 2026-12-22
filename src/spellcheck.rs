//! Local-only spell check using installed `hunspell` or `aspell` (no network, no temp files).

use std::io::Write;
use std::process::{Command, Stdio};

/// Detected local spell-check backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellBackend {
    Hunspell,
    Aspell,
}

impl SpellBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hunspell => "hunspell (local)",
            Self::Aspell => "aspell (local)",
        }
    }
}

/// Detects an installed local spell-check CLI backend.
pub fn detect_backend() -> Option<SpellBackend> {
    if command_exists("hunspell") {
        Some(SpellBackend::Hunspell)
    } else if command_exists("aspell") {
        Some(SpellBackend::Aspell)
    } else {
        None
    }
}

fn command_exists(name: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file()
    })
}

/// Returns a set of misspelled words found locally in `text` via stdin pipe (never writes temp files).
pub fn find_misspelled_words(text: &str, backend: SpellBackend) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut cmd = match backend {
        SpellBackend::Hunspell => {
            let mut c = Command::new("hunspell");
            c.args(["-l", "-i", "UTF-8"]);
            c
        }
        SpellBackend::Aspell => {
            let mut c = Command::new("aspell");
            c.args(["list", "--encoding=utf-8"]);
            c
        }
    };
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let Ok(mut child) = cmd.spawn() else {
        return Vec::new();
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let Ok(output) = child.wait_with_output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    let mut words: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    words.sort();
    words.dedup();
    words
}

/// Computes `(start_char_offset, end_char_offset)` spans for every exact whole-word match of `misspelled`.
pub fn locate_word_spans(text: &str, misspelled: &[String]) -> Vec<(usize, usize)> {
    if misspelled.is_empty() {
        return Vec::new();
    }
    let set: std::collections::HashSet<&str> = misspelled.iter().map(String::as_str).collect();
    let mut spans = Vec::new();
    let mut in_word = false;
    let mut start_char = 0usize;
    let mut start_byte = 0usize;
    let mut char_idx = 0usize;

    for (byte_idx, ch) in text.char_indices() {
        let is_word = ch.is_alphabetic() || ch == '\'';
        if is_word && !in_word {
            in_word = true;
            start_char = char_idx;
            start_byte = byte_idx;
        } else if !is_word && in_word {
            in_word = false;
            let word = &text[start_byte..byte_idx];
            if set.contains(word) {
                spans.push((start_char, char_idx));
            }
        }
        char_idx += 1;
    }
    if in_word {
        let word = &text[start_byte..];
        if set.contains(word) {
            spans.push((start_char, char_idx));
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locate_spans_handles_punctuation_and_end() {
        let text = "Hello wrold, this is a tset";
        let spans = locate_word_spans(text, &["wrold".into(), "tset".into()]);
        assert_eq!(spans, vec![(6, 11), (23, 27)]);
    }
}
