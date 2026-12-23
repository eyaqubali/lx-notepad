//! Print support (`Ctrl+P`) using GTK4's native `PrintOperation` and Pango layout.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk4::pango;
use libadwaita as adw;

use crate::tab::NoteTab;

/// Opens the system print dialog for the given tab's plain-text contents.
/// Reports any GTK/portal/CUPS error explicitly instead of failing silently.
pub fn print_tab(parent: &adw::ApplicationWindow, tab: &NoteTab, font_desc: &str) {
    let text = tab.full_text();
    let title = tab.current_title();
    let font_str = font_desc.to_string();

    let op = gtk4::PrintOperation::new();
    op.set_job_name(&title);
    op.set_use_full_page(false);
    op.set_embed_page_setup(true);
    op.set_allow_async(false);

    let lines_per_page: Rc<RefCell<usize>> = Rc::new(RefCell::new(50));
    let lines: Rc<Vec<String>> = Rc::new(text.lines().map(ToOwned::to_owned).collect());
    let lpp_begin = lines_per_page.clone();
    let lines_begin = lines.clone();
    let font_begin = font_str.clone();

    op.connect_begin_print(move |op, context| {
        let height = context.height();
        let layout = context.create_pango_layout();
        let mut desc = pango::FontDescription::from_string(&font_begin);
        desc.set_size(9 * pango::SCALE);
        layout.set_font_description(Some(&desc));
        layout.set_text("Ag");
        let (_, line_h) = layout.pixel_size();
        let step = (line_h.max(10) as f64) * 1.3;
        let per_page = ((height / step).floor() as usize).max(1);
        *lpp_begin.borrow_mut() = per_page;

        let total_lines = lines_begin.len().max(1);
        let num_pages = total_lines.div_ceil(per_page) as i32;
        op.set_n_pages(num_pages);
    });

    let lpp_draw = lines_per_page;
    let lines_draw = lines;
    let font_draw = font_str;
    op.connect_draw_page(move |_, context, page_nr| {
        let cr = context.cairo_context();
        let per_page = *lpp_draw.borrow();
        let start = (page_nr as usize) * per_page;
        let end = (start + per_page).min(lines_draw.len());
        let page_text = if start < end {
            lines_draw[start..end].join("\n")
        } else {
            String::new()
        };

        let layout = context.create_pango_layout();
        let mut desc = pango::FontDescription::from_string(&font_draw);
        desc.set_size(9 * pango::SCALE);
        layout.set_font_description(Some(&desc));
        layout.set_width((context.width() * pango::SCALE as f64) as i32);
        layout.set_wrap(pango::WrapMode::WordChar);
        layout.set_text(&page_text);

        cr.set_source_rgb(0.0, 0.0, 0.0);
        cr.move_to(0.0, 0.0);
        show_pango_layout(&cr, &layout);
    });

    match op.run(gtk4::PrintOperationAction::PrintDialog, Some(parent)) {
        Ok(gtk4::PrintOperationResult::Error) => {
            let detail = op
                .error()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "Unknown print error.".to_string());
            show_print_error(parent, &detail);
        }
        Err(e) => {
            show_print_error(parent, &e.to_string());
        }
        Ok(_) => {}
    }
}

fn show_print_error(parent: &adw::ApplicationWindow, detail: &str) {
    let dialog = adw::AlertDialog::builder()
        .heading("Could Not Open Print Dialog")
        .body(format!(
            "{detail}\n\nCheck that a printer or Print-to-File backend is available, or export your note using File → Save As…"
        ))
        .build();
    dialog.add_response("ok", "OK");
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("ok");
    dialog.present(Some(parent));
}

fn show_pango_layout(cr: &gtk4::cairo::Context, layout: &pango::Layout) {
    use gtk4::glib::translate::ToGlibPtr;
    unsafe extern "C" {
        fn pango_cairo_show_layout(
            cr: *mut std::ffi::c_void,
            layout: *mut pango::ffi::PangoLayout,
        );
    }
    unsafe {
        pango_cairo_show_layout(cr.to_raw_none().cast(), layout.to_glib_none().0);
    }
}
