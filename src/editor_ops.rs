//! GTK buffer operations bridging `smart_format` into undoable editor edits and smart keys.

use gtk4::{gdk, glib, prelude::*};
use sourceview5 as sv;

use crate::smart_format::{
    EnterAction, HORIZONTAL_DIVIDER, ListKind, handle_enter_on_line, indent_lines, is_list_line,
    outdent_lines, remove_blank_lines, renumber_lists, sort_lines, to_title_case,
    toggle_checklist_done, toggle_list_lines, trim_trailing_spaces,
};
use crate::tab::NoteTab;

/// Installs smart Enter (list continuation/exit), Tab/Shift+Tab (indent/outdent),
/// Alt+Up/Down (move lines), and optional inline auto-pair (`()`, `[]`, `{}`, `""`, `''`).
pub fn attach_smart_keys(tab: &NoteTab, auto_pair_enabled: std::rc::Rc<std::cell::Cell<bool>>) {
    let key_ctrl = gtk4::EventControllerKey::new();
    key_ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let buffer = tab.buffer.clone();
    let view = tab.view.clone();
    let pending_bold = tab.pending_bold.clone();
    let pending_italic = tab.pending_italic.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, mods| {
        if !view.is_editable() {
            return glib::Propagation::Proceed;
        }
        let relevant_mods = mods & (gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::SUPER_MASK);

        match key {
            gdk::Key::Up if relevant_mods == gdk::ModifierType::ALT_MASK => {
                pending_bold.set(false);
                pending_italic.set(false);
                move_selected_lines(&buffer, -1);
                return glib::Propagation::Stop;
            }
            gdk::Key::Down if relevant_mods == gdk::ModifierType::ALT_MASK => {
                pending_bold.set(false);
                pending_italic.set(false);
                move_selected_lines(&buffer, 1);
                return glib::Propagation::Stop;
            }
            gdk::Key::Left
            | gdk::Key::Right
            | gdk::Key::Up
            | gdk::Key::Down
            | gdk::Key::Home
            | gdk::Key::End
            | gdk::Key::Page_Up
            | gdk::Key::Page_Down => {
                pending_bold.set(false);
                pending_italic.set(false);
            }
            gdk::Key::Return | gdk::Key::KP_Enter if relevant_mods.is_empty() => {
                pending_bold.set(false);
                pending_italic.set(false);
                if handle_smart_enter(&buffer) {
                    return glib::Propagation::Stop;
                }
            }
            gdk::Key::Tab if relevant_mods.is_empty() => {
                if handle_smart_tab(&buffer, false) {
                    return glib::Propagation::Stop;
                }
            }
            gdk::Key::ISO_Left_Tab | gdk::Key::Tab
                if relevant_mods == gdk::ModifierType::SHIFT_MASK =>
            {
                if handle_smart_tab(&buffer, true) {
                    return glib::Propagation::Stop;
                }
            }
            gdk::Key::BackSpace
                if relevant_mods.is_empty() && auto_pair_enabled.get() && !buffer.has_selection() =>
            {
                if handle_auto_pair_backspace(&buffer) {
                    return glib::Propagation::Stop;
                }
            }
            _ => {
                let no_cmd_mods = !mods.contains(gdk::ModifierType::CONTROL_MASK)
                    && !mods.contains(gdk::ModifierType::ALT_MASK)
                    && !mods.contains(gdk::ModifierType::SUPER_MASK);
                if no_cmd_mods
                    && let Some(ch) = key.to_unicode()
                    && !ch.is_control()
                {
                    let pb = pending_bold.get();
                    let pi = pending_italic.get();
                    if (pb || pi) && !ch.is_whitespace() && !buffer.has_selection() {
                        pending_bold.set(false);
                        pending_italic.set(false);
                        let marker = match (pb, pi) {
                            (true, true) => "***",
                            (true, false) => "**",
                            (false, true) => "*",
                            (false, false) => "",
                        };
                        let cur = buffer.iter_at_mark(&buffer.get_insert());
                        let start_off = cur.offset();
                        let wrapped = format!("{marker}{ch}{marker}");
                        buffer.begin_user_action();
                        let mut ins = buffer.iter_at_offset(start_off);
                        buffer.insert(&mut ins, &wrapped);
                        buffer.end_user_action();
                        let inner_cur =
                            buffer.iter_at_offset(start_off + marker.chars().count() as i32 + 1);
                        buffer.place_cursor(&inner_cur);
                        return glib::Propagation::Stop;
                    }
                    if auto_pair_enabled.get() && handle_auto_pair_char(&buffer, ch) {
                        return glib::Propagation::Stop;
                    }
                }
            }
        }
        glib::Propagation::Proceed
    });
    tab.view.add_controller(key_ctrl);
}

fn matching_closer(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        _ => None,
    }
}

fn is_closing_pair_char(ch: char) -> bool {
    matches!(ch, ')' | ']' | '}' | '"' | '\'')
}

fn handle_auto_pair_char(buffer: &sv::Buffer, ch: char) -> bool {
    // Wrap selection if user types an opening delimiter with text selected.
    if let Some((start, end)) = buffer.selection_bounds() {
        if let Some(close) = matching_closer(ch) {
            let selected = buffer.text(&start, &end, true).to_string();
            let start_off = start.offset();
            let mut s = start;
            let mut e = end;
            buffer.begin_user_action();
            buffer.delete(&mut s, &mut e);
            let mut ins = buffer.iter_at_offset(start_off);
            let wrapped = format!("{ch}{selected}{close}");
            buffer.insert(&mut ins, &wrapped);
            let sel_s = buffer.iter_at_offset(start_off + 1);
            let sel_e = buffer.iter_at_offset(start_off + 1 + selected.chars().count() as i32);
            buffer.select_range(&sel_s, &sel_e);
            buffer.end_user_action();
            return true;
        }
        return false;
    }

    // Skip over an identical closing character right after the cursor.
    let cursor = buffer.iter_at_mark(&buffer.get_insert());
    if is_closing_pair_char(ch) && cursor.char() == ch {
        let mut next = cursor;
        next.forward_char();
        buffer.place_cursor(&next);
        return true;
    }

    if let Some(close) = matching_closer(ch) {
        let pair = format!("{ch}{close}");
        buffer.begin_user_action();
        buffer.insert_at_cursor(&pair);
        let mut back = buffer.iter_at_mark(&buffer.get_insert());
        back.backward_char();
        buffer.place_cursor(&back);
        buffer.end_user_action();
        return true;
    }
    false
}

fn handle_auto_pair_backspace(buffer: &sv::Buffer) -> bool {
    let cursor = buffer.iter_at_mark(&buffer.get_insert());
    if cursor.is_start() || cursor.is_end() {
        return false;
    }
    let mut prev = cursor;
    prev.backward_char();
    let open = prev.char();
    let close = cursor.char();
    if matching_closer(open) == Some(close) {
        let mut next = cursor;
        next.forward_char();
        buffer.begin_user_action();
        buffer.delete(&mut prev, &mut next);
        buffer.end_user_action();
        return true;
    }
    false
}

fn handle_smart_enter(buffer: &sv::Buffer) -> bool {
    if buffer.has_selection() {
        return false;
    }
    let cursor = buffer.iter_at_mark(&buffer.get_insert());
    let Some(line_start) = buffer.iter_at_line(cursor.line()) else {
        return false;
    };
    let mut line_end = cursor;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    let before = buffer.text(&line_start, &cursor, false);
    let after = buffer.text(&cursor, &line_end, false);

    match handle_enter_on_line(&before, &after) {
        EnterAction::Normal => false,
        EnterAction::Continue(prefix) => {
            buffer.begin_user_action();
            buffer.insert_at_cursor(&format!("\n{prefix}"));
            buffer.end_user_action();
            true
        }
        EnterAction::ExitList => {
            let mut del_start = line_start;
            let mut del_end = line_end;
            buffer.begin_user_action();
            buffer.delete(&mut del_start, &mut del_end);
            buffer.end_user_action();
            true
        }
    }
}

fn handle_smart_tab(buffer: &sv::Buffer, outdent: bool) -> bool {
    if buffer.has_selection() {
        if outdent {
            transform_selected_lines(buffer, outdent_lines);
        } else {
            transform_selected_lines(buffer, indent_lines);
        }
        return true;
    }
    let cursor = buffer.iter_at_mark(&buffer.get_insert());
    let Some(line_start) = buffer.iter_at_line(cursor.line()) else {
        return false;
    };
    let mut line_end = line_start;
    if !line_end.ends_line() {
        line_end.forward_to_line_end();
    }
    let line = buffer.text(&line_start, &line_end, false);
    if outdent || is_list_line(&line) {
        if outdent {
            transform_selected_lines(buffer, outdent_lines);
        } else {
            transform_selected_lines(buffer, indent_lines);
        }
        return true;
    }
    false
}

/// Returns `(start, end)` spanning full lines covered by the current selection or cursor line.
fn selected_line_bounds(buffer: &sv::Buffer) -> (gtk4::TextIter, gtk4::TextIter) {
    let (mut start, mut end) = if let Some((s, e)) = buffer.selection_bounds() {
        (s, e)
    } else {
        let c = buffer.iter_at_mark(&buffer.get_insert());
        (c, c)
    };
    let start_line = start.line();
    let mut end_line = end.line();
    if end_line > start_line && end.starts_line() {
        end_line -= 1;
    }
    start = buffer
        .iter_at_line(start_line)
        .unwrap_or_else(|| buffer.start_iter());
    end = buffer
        .iter_at_line(end_line)
        .unwrap_or_else(|| buffer.end_iter());
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    (start, end)
}

/// Applies `transform` to the full lines covering the selection (or the current line).
pub fn transform_selected_lines(buffer: &sv::Buffer, transform: impl FnOnce(&str) -> String) {
    let (mut start, mut end) = selected_line_bounds(buffer);
    let original = buffer.text(&start, &end, true);
    let updated = transform(&original);
    if updated == original.as_str() {
        return;
    }
    let start_offset = start.offset();
    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    let mut insert_at = buffer.iter_at_offset(start_offset);
    buffer.insert(&mut insert_at, &updated);
    let sel_start = buffer.iter_at_offset(start_offset);
    let sel_end = buffer.iter_at_offset(start_offset + updated.chars().count() as i32);
    if original.contains('\n') {
        buffer.select_range(&sel_start, &sel_end);
    } else {
        buffer.place_cursor(&sel_end);
    }
    buffer.end_user_action();
}

/// Applies `transform` to selected text, or the entire buffer if nothing is selected.
pub fn transform_selection_or_all(buffer: &sv::Buffer, transform: impl FnOnce(&str) -> String) {
    let (mut start, mut end, had_selection) = if let Some((s, e)) = buffer.selection_bounds() {
        (s, e, true)
    } else {
        (buffer.start_iter(), buffer.end_iter(), false)
    };
    let original = buffer.text(&start, &end, true);
    let updated = transform(&original);
    if updated == original.as_str() {
        return;
    }
    let start_offset = start.offset();
    buffer.begin_user_action();
    buffer.delete(&mut start, &mut end);
    let mut insert_at = buffer.iter_at_offset(start_offset);
    buffer.insert(&mut insert_at, &updated);
    if had_selection {
        let sel_start = buffer.iter_at_offset(start_offset);
        let sel_end = buffer.iter_at_offset(start_offset + updated.chars().count() as i32);
        buffer.select_range(&sel_start, &sel_end);
    }
    buffer.end_user_action();
}

pub fn toggle_list(buffer: &sv::Buffer, kind: ListKind) {
    transform_selected_lines(buffer, |text| toggle_list_lines(text, kind));
}

pub fn toggle_done(buffer: &sv::Buffer) {
    transform_selected_lines(buffer, toggle_checklist_done);
}

pub fn renumber_buffer_lists(buffer: &sv::Buffer) {
    transform_selection_or_all(buffer, renumber_lists);
}

pub fn indent_selection(buffer: &sv::Buffer) {
    transform_selected_lines(buffer, indent_lines);
}

pub fn outdent_selection(buffer: &sv::Buffer) {
    transform_selected_lines(buffer, outdent_lines);
}

pub fn sort_selected_lines(buffer: &sv::Buffer, ascending: bool) {
    transform_selected_lines(buffer, |t| sort_lines(t, ascending));
}

pub fn trim_spaces(buffer: &sv::Buffer) {
    transform_selection_or_all(buffer, trim_trailing_spaces);
}

pub fn strip_blank_lines(buffer: &sv::Buffer) {
    transform_selection_or_all(buffer, remove_blank_lines);
}

pub fn convert_case_upper(buffer: &sv::Buffer) {
    transform_selection_or_all(buffer, str::to_uppercase);
}

pub fn convert_case_lower(buffer: &sv::Buffer) {
    transform_selection_or_all(buffer, str::to_lowercase);
}

pub fn convert_case_title(buffer: &sv::Buffer) {
    transform_selection_or_all(buffer, to_title_case);
}

pub fn insert_divider(buffer: &sv::Buffer) {
    buffer.begin_user_action();
    let cursor = buffer.iter_at_mark(&buffer.get_insert());
    let prefix = if cursor.starts_line() { "" } else { "\n" };
    buffer.insert_at_cursor(&format!("{prefix}{HORIZONTAL_DIVIDER}\n"));
    buffer.end_user_action();
}

pub fn duplicate_line_or_selection(buffer: &sv::Buffer) {
    buffer.begin_user_action();
    if let Some((start, mut end)) = buffer.selection_bounds() {
        let text = buffer.text(&start, &end, true).to_string();
        buffer.insert(&mut end, &text);
    } else {
        let (start, mut end) = selected_line_bounds(buffer);
        let line = buffer.text(&start, &end, false).to_string();
        let insert_text = format!("\n{line}");
        buffer.insert(&mut end, &insert_text);
    }
    buffer.end_user_action();
}

pub fn move_selected_lines(buffer: &sv::Buffer, direction: i32) {
    let (start, end) = selected_line_bounds(buffer);
    let first_line = start.line();
    let last_line = end.line();
    let total_lines = buffer.line_count();

    if direction < 0 && first_line == 0 {
        return;
    }
    if direction > 0 && last_line >= total_lines - 1 {
        return;
    }

    let full_start = buffer.start_iter();
    let full_end = buffer.end_iter();
    let full = buffer.text(&full_start, &full_end, true);
    let eol = if full.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<&str> = full
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();

    let f = first_line as usize;
    let l = last_line as usize;
    if l >= lines.len() {
        return;
    }

    let (new_first, new_last) = if direction < 0 {
        let above = lines.remove(f - 1);
        lines.insert(l, above);
        (f - 1, l - 1)
    } else {
        let below = lines.remove(l + 1);
        lines.insert(f, below);
        (f + 1, l + 1)
    };

    let updated = lines.join(eol);
    let had_sel = buffer.has_selection();
    buffer.begin_user_action();
    buffer.set_text(&updated);
    if let (Some(ns), Some(mut ne)) = (
        buffer.iter_at_line(new_first as i32),
        buffer.iter_at_line(new_last as i32),
    ) {
        if had_sel {
            if !ne.ends_line() {
                ne.forward_to_line_end();
            }
            buffer.select_range(&ns, &ne);
        } else {
            buffer.place_cursor(&ns);
        }
    }
    buffer.end_user_action();
}
