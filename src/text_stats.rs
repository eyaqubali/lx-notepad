use unicode_segmentation::UnicodeSegmentation;

pub const DEFAULT_TAB_TITLE: &str = "Untitled";
pub const MAX_AUTO_TITLE_GRAPHEMES: usize = 36;
pub const DEFAULT_FONT_SIZE_PT: f64 = 11.0;
pub const MIN_ZOOM_PERCENT: u32 = 50;
pub const MAX_ZOOM_PERCENT: u32 = 300;
pub const ZOOM_STEP_PERCENT: u32 = 10;

/// Detected line ending style for a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
    Mixed,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::Crlf => "CRLF",
            Self::Mixed => "LF/CRLF",
        }
    }
}

/// Summary statistics computed for a text buffer or selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextStats {
    pub words: usize,
    pub chars: usize,
    pub line_ending: LineEnding,
}

/// Computes Unicode-accurate word count, grapheme character count, and line endings.
///
/// Uses `unicode_words()` and `graphemes(true)` so scripts such as Bengali and Arabic
/// (including combining marks and conjuncts) and emoji sequences are counted accurately.
pub fn compute_stats(text: &str) -> TextStats {
    let words = text.unicode_words().count();
    let chars = text.graphemes(true).count();
    let line_ending = detect_line_ending(text);
    TextStats {
        words,
        chars,
        line_ending,
    }
}

/// Computes word and grapheme character counts for a selected slice.
pub fn compute_selection_counts(text: &str) -> (usize, usize) {
    (text.unicode_words().count(), text.graphemes(true).count())
}

/// Extended document statistics for the status-bar popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetailedTextStats {
    pub lines: usize,
    pub paragraphs: usize,
    pub words: usize,
    pub chars: usize,
    pub utf8_bytes: usize,
    pub reading_time_secs: usize,
}

pub fn compute_detailed_stats(text: &str) -> DetailedTextStats {
    let words = text.unicode_words().count();
    let chars = text.graphemes(true).count();
    let utf8_bytes = text.len();
    let lines = if text.is_empty() {
        1
    } else {
        text.split('\n').count()
    };
    let paragraphs = text
        .split('\n')
        .fold((0usize, false), |(count, in_para), line| {
            let non_empty = !line.trim().is_empty();
            if non_empty && !in_para {
                (count + 1, true)
            } else if !non_empty {
                (count, false)
            } else {
                (count, true)
            }
        })
        .0;
    // Average reading speed ~200 words per minute.
    let reading_time_secs = if words == 0 {
        0
    } else {
        ((words * 60) / 200).max(1)
    };
    DetailedTextStats {
        lines,
        paragraphs,
        words,
        chars,
        utf8_bytes,
        reading_time_secs,
    }
}

pub fn format_byte_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn format_reading_time(secs: usize) -> String {
    if secs == 0 {
        "0 sec".to_string()
    } else if secs < 60 {
        format!("{secs} sec")
    } else {
        let mins = secs / 60;
        let rem = secs % 60;
        if rem == 0 {
            format!("{mins} min")
        } else {
            format!("{mins} min {rem} sec")
        }
    }
}

/// Detects whether `text` uses LF, CRLF, or mixed line endings.
/// Returns `LineEnding::Lf` when there are no line breaks.
pub fn detect_line_ending(text: &str) -> LineEnding {
    let bytes = text.as_bytes();
    let mut has_lf = false;
    let mut has_crlf = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
            has_crlf = true;
            if has_lf {
                return LineEnding::Mixed;
            }
            i += 2;
            continue;
        }
        if bytes[i] == b'\n' {
            has_lf = true;
            if has_crlf {
                return LineEnding::Mixed;
            }
        }
        i += 1;
    }
    if has_crlf {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    }
}

/// Converts all CRLF and LF line endings in `text` to `target`.
pub fn convert_line_endings(text: &str, target: LineEnding) -> String {
    let target_seq = match target {
        LineEnding::Lf | LineEnding::Mixed => "\n",
        LineEnding::Crlf => "\r\n",
    };
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
            out.push_str(target_seq);
        } else if ch == '\n' {
            out.push_str(target_seq);
        } else {
            out.push(ch);
        }
    }
    out
}

/// Derives a display tab title from the first non-empty line of a note.
/// Falls back to `DEFAULT_TAB_TITLE` when empty or whitespace-only.
pub fn title_from_content(text: &str) -> String {
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let mut graphemes = trimmed.graphemes(true);
            let mut title = String::new();
            for _ in 0..MAX_AUTO_TITLE_GRAPHEMES {
                match graphemes.next() {
                    Some(g) => title.push_str(g),
                    None => return title,
                }
            }
            if graphemes.next().is_some() {
                title.push('…');
            }
            return title;
        }
    }
    DEFAULT_TAB_TITLE.to_string()
}

/// Clamps zoom percentage to the supported range.
pub fn clamp_zoom(percent: i32) -> u32 {
    percent.clamp(MIN_ZOOM_PERCENT as i32, MAX_ZOOM_PERCENT as i32) as u32
}

/// Computes the CSS font size in points for a zoom percentage.
pub fn font_size_pt_for_zoom(percent: u32) -> f64 {
    DEFAULT_FONT_SIZE_PT * (f64::from(clamp_zoom(percent as i32)) / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_empty_and_whitespace() {
        assert_eq!(
            compute_stats(""),
            TextStats {
                words: 0,
                chars: 0,
                line_ending: LineEnding::Lf
            }
        );
        assert_eq!(
            compute_stats("   \n\t  "),
            TextStats {
                words: 0,
                chars: 7,
                line_ending: LineEnding::Lf
            }
        );
    }

    #[test]
    fn stats_ascii_and_crlf() {
        let stats = compute_stats("Hello, world!\r\nSecond line.");
        assert_eq!(stats.words, 4);
        assert_eq!(stats.line_ending, LineEnding::Crlf);
    }

    #[test]
    fn stats_mixed_line_endings() {
        assert_eq!(detect_line_ending("a\nb\r\nc"), LineEnding::Mixed);
        assert_eq!(detect_line_ending("a\nb\nc"), LineEnding::Lf);
        assert_eq!(detect_line_ending("a\r\nb\r\nc"), LineEnding::Crlf);
        assert_eq!(detect_line_ending("single line"), LineEnding::Lf);
    }

    #[test]
    fn convert_line_endings_roundtrip() {
        let src = "one\ntwo\r\nthree\n";
        assert_eq!(
            convert_line_endings(src, LineEnding::Crlf),
            "one\r\ntwo\r\nthree\r\n"
        );
        assert_eq!(
            convert_line_endings(src, LineEnding::Lf),
            "one\ntwo\nthree\n"
        );
    }

    #[test]
    fn stats_bengali_unicode() {
        let text = "আমি বাংলায় গান গাই";
        let stats = compute_stats(text);
        assert_eq!(stats.words, 4);
        assert!(stats.chars > 0);
        // Ensure grapheme count never exceeds Unicode scalar value count.
        assert!(stats.chars <= text.chars().count());
    }

    #[test]
    fn stats_arabic_unicode() {
        let text = "مرحبا بالعالم من بروغوباد";
        let stats = compute_stats(text);
        assert_eq!(stats.words, 4);
        assert!(stats.chars > 0);
    }

    #[test]
    fn stats_emoji_graphemes() {
        let (words, chars) = compute_selection_counts("hi 👩‍💻");
        assert_eq!(words, 1);
        assert_eq!(chars, 4); // 'h', 'i', ' ', '👩‍💻'
    }

    #[test]
    fn title_derivation() {
        assert_eq!(title_from_content(""), DEFAULT_TAB_TITLE);
        assert_eq!(title_from_content("   \n\n  "), DEFAULT_TAB_TITLE);
        assert_eq!(
            title_from_content("\n  Meeting notes  \nSecond line"),
            "Meeting notes"
        );
        assert_eq!(title_from_content("নতুন নোট\nবিস্তারিত"), "নতুন নোট");

        let long = "abcdefghijklmnopqrstuvwxyz0123456789EXTRA";
        let derived = title_from_content(long);
        assert!(derived.ends_with('…'));
        assert_eq!(derived.graphemes(true).count(), MAX_AUTO_TITLE_GRAPHEMES + 1);
    }

    #[test]
    fn zoom_clamping_and_font_size() {
        assert_eq!(clamp_zoom(10), MIN_ZOOM_PERCENT);
        assert_eq!(clamp_zoom(500), MAX_ZOOM_PERCENT);
        assert_eq!(clamp_zoom(120), 120);
        assert!((font_size_pt_for_zoom(100) - DEFAULT_FONT_SIZE_PT).abs() < f64::EPSILON);
        assert!((font_size_pt_for_zoom(200) - DEFAULT_FONT_SIZE_PT * 2.0).abs() < f64::EPSILON);
    }

    #[test]
    fn detailed_stats_and_formatting() {
        let d = compute_detailed_stats("First para line 1\nline 2\n\nSecond para");
        assert_eq!(d.lines, 4);
        assert_eq!(d.paragraphs, 2);
        assert_eq!(d.words, 8);
        assert_eq!(format_byte_size(512), "512 B");
        assert_eq!(format_byte_size(2048), "2.0 KB");
        assert_eq!(format_reading_time(0), "0 sec");
        assert_eq!(format_reading_time(125), "2 min 5 sec");
    }

    #[test]
    fn large_10mb_and_50mb_stats_performance() {
        let chunk = "Hello world বাংলা مرحبا 12345 line ending test.\n";
        let ten_mb = chunk.repeat((10 * 1024 * 1024) / chunk.len());
        let start10 = std::time::Instant::now();
        let stats10 = compute_stats(&ten_mb);
        let elapsed10 = start10.elapsed();
        assert!(stats10.words > 100_000);
        println!("10 MB stats: {} words, {} chars in {:?}", stats10.words, stats10.chars, elapsed10);

        let fifty_mb = chunk.repeat((50 * 1024 * 1024) / chunk.len());
        let start50 = std::time::Instant::now();
        let stats50 = compute_stats(&fifty_mb);
        let elapsed50 = start50.elapsed();
        assert!(stats50.words > 500_000);
        println!("50 MB stats: {} words, {} chars in {:?}", stats50.words, stats50.chars, elapsed50);
    }
}
