//! Janet API for UI customisation: per-buffer header lines.

use super::{conv, with_editor, with_editor_try};
use evil_janet::*;

// ── Buffer header line ────────────────────────────────────────────────────────

/// (buffer/set-header-line buf text)
///
/// Set the text drawn above the buffer content area.  Pass `nil`
/// to clear the header line.
unsafe extern "C-unwind" fn c_buffer_set_header_line(argc: i32, argv: *mut Janet) -> Janet {
    with_editor_try(|ed| {
        let buf_key = (unsafe { conv::get_int(argc, argv, 0) })
            .ok_or_else(|| "buffer/set-header-line requires a buffer key".to_string())?;
        if let Some(arc) = ed.buffers.get_mut(buf_key as usize) {
            let mut buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            if argc > 1 && unsafe { janet_checktype(*argv.add(1), JanetType_JANET_NIL) } != 0 {
                buf.header_line = None;
            } else {
                buf.header_line = unsafe { conv::get_str(argc, argv, 1) };
            }
        }
        Ok(conv::nil())
    })
}

/// (buffer/header-line buf) → text or nil
///
/// Return the current header line text for the buffer, or nil if none is set.
unsafe extern "C-unwind" fn c_buffer_header_line(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| {
        let Some(buf_key) = (unsafe { conv::get_int(argc, argv, 0) }) else {
            return conv::nil();
        };
        if let Some(arc) = ed.buffers.get(buf_key as usize) {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            match &buf.header_line {
                Some(text) => conv::string(text),
                None => conv::nil(),
            }
        } else {
            conv::nil()
        }
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"buffer/set-header-line".as_ptr() as *const _,
            cfun: Some(c_buffer_set_header_line),
            documentation: c"Set or clear the header line text for a buffer".as_ptr() as *const _,
        },
        JanetReg {
            name: c"buffer/header-line".as_ptr() as *const _,
            cfun: Some(c_buffer_header_line),
            documentation: c"Return the header line text for a buffer, or nil".as_ptr() as *const _,
        },
    ]
}
