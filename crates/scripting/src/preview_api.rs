//! Janet API — custom non-text viewers and live preview panes.

use evil_janet::*;
use kernel::state::preview::{
    CustomViewerSpec, PreviewMode, ViewerKind, detect_dev_server_url, parse_csv_preview,
    render_markdown_preview,
};

use super::conv;
use super::jtable;
use super::with_editor;

/// `(preview/register spec)` → `:ok`
unsafe extern "C-unwind" fn c_preview_register(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        if argc < 1 || !jtable::is_spec(*argv) {
            conv::signal_err("preview/register: spec table or struct required");
        }
        let spec = *argv;
        let id = jtable::get_str(spec, "id").unwrap_or_default();
        let kind_str = jtable::get_str(spec, "kind").unwrap_or_else(|| "web".into());
        let Some(kind) = ViewerKind::parse(&kind_str) else {
            conv::signal_err(&format!("preview/register: unknown kind {kind_str:?}"));
        };
        let extensions = jtable::get_str_array(spec, "extensions").unwrap_or_default();
        let title = jtable::get_str(spec, "title").unwrap_or_else(|| id.clone());
        if let Err(e) = ed.previews.register(CustomViewerSpec {
            id,
            kind,
            extensions,
            title,
        }) {
            conv::signal_err(&format!("preview/register: {e}"));
        }
        conv::keyword("ok")
    })
}

/// `(preview/viewer-for-path path)` → `{:id :kind :title}` or nil
unsafe extern "C-unwind" fn c_preview_viewer_for_path(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(path) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(v) = ed.previews.viewer_for_path(&path) else {
            return conv::nil();
        };
        let tbl = janet_table(3);
        janet_table_put(tbl, conv::keyword("id"), conv::string(&v.id));
        janet_table_put(tbl, conv::keyword("kind"), conv::string(v.kind.as_str()));
        janet_table_put(tbl, conv::keyword("title"), conv::string(&v.title));
        janet_wrap_table(tbl)
    })
}

/// `(preview/open spec)` → session-id integer
unsafe extern "C-unwind" fn c_preview_open(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        if argc < 1 || !jtable::is_spec(*argv) {
            conv::signal_err("preview/open: spec table or struct required");
        }
        let spec = *argv;
        let kind_str = jtable::get_str(spec, "kind").unwrap_or_else(|| "web".into());
        let Some(kind) = ViewerKind::parse(&kind_str) else {
            conv::signal_err(&format!("preview/open: unknown kind {kind_str:?}"));
        };
        let title = jtable::get_str(spec, "title").unwrap_or_else(|| "Preview".into());
        let path = jtable::get_str(spec, "path");
        let url = jtable::get_str(spec, "url");
        let content = jtable::get_str(spec, "content").unwrap_or_default();
        let buffer_id = jtable::get_int(spec, "buffer-id").map(|id| id as usize);
        let id = if let Some(buf_id) = buffer_id {
            ed.previews
                .open_for_buffer(buf_id, kind, title, path, content, PreviewMode::Split)
        } else {
            ed.previews.open_session(kind, title, path, url, content)
        };
        ed.frame_dirty = true;
        conv::integer(id as i32)
    })
}

/// `(preview/close id)` → bool
unsafe extern "C-unwind" fn c_preview_close(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(id) = conv::get_int(argc, argv, 0) else {
            return conv::boolean(false);
        };
        let closed = ed.previews.close_session(id as u64);
        if closed {
            ed.frame_dirty = true;
        }
        conv::boolean(closed)
    })
}

/// `(preview/list)` → array of session tables
unsafe extern "C-unwind" fn c_preview_list(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let sessions = ed.previews.sessions();
        let arr = janet_array(sessions.len() as i32);
        for s in sessions {
            let tbl = janet_table(8);
            janet_table_put(tbl, conv::keyword("id"), conv::integer(s.id as i32));
            janet_table_put(
                tbl,
                conv::keyword("buffer-id"),
                s.buffer_id
                    .map(|id| conv::integer(id as i32))
                    .unwrap_or_else(conv::nil),
            );
            janet_table_put(tbl, conv::keyword("kind"), conv::string(s.kind.as_str()));
            janet_table_put(tbl, conv::keyword("mode"), conv::string(s.mode.as_str()));
            janet_table_put(tbl, conv::keyword("title"), conv::string(&s.title));
            janet_table_put(
                tbl,
                conv::keyword("path"),
                s.source_path
                    .as_deref()
                    .map(conv::string)
                    .unwrap_or_else(conv::nil),
            );
            janet_table_put(
                tbl,
                conv::keyword("url"),
                s.url.as_deref().map(conv::string).unwrap_or_else(conv::nil),
            );
            janet_table_put(tbl, conv::keyword("viewport"), conv::string(&s.viewport));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

/// `(preview/set-viewport id preset)` → bool
unsafe extern "C-unwind" fn c_preview_set_viewport(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(id) = conv::get_int(argc, argv, 0) else {
            return conv::boolean(false);
        };
        let Some(preset) = conv::get_str(argc, argv, 1) else {
            return conv::boolean(false);
        };
        let ok = ed.previews.set_viewport(id as u64, &preset);
        if ok {
            ed.frame_dirty = true;
        }
        conv::boolean(ok)
    })
}

/// `(preview/detect-url line)` → url string or nil
unsafe extern "C-unwind" fn c_preview_detect_url(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(line) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        match detect_dev_server_url(&line) {
            Some(url) => {
                ed.previews.last_dev_server_url = Some(url.clone());
                conv::string(&url)
            }
            None => conv::nil(),
        }
    })
}

/// `(preview/parse-csv text &opt max-rows)` → `{:headers [...] :rows [[...]]}`
unsafe extern "C-unwind" fn c_preview_parse_csv(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|_ed| unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let max_rows = conv::get_int(argc, argv, 1).unwrap_or(200).max(0) as usize;
        let parsed = parse_csv_preview(&text, max_rows);
        let tbl = janet_table(2);
        let headers = janet_array(parsed.headers.len() as i32);
        for h in &parsed.headers {
            janet_array_push(headers, conv::string(h));
        }
        let rows = janet_array(parsed.rows.len() as i32);
        for row in &parsed.rows {
            let r = janet_array(row.len() as i32);
            for cell in row {
                janet_array_push(r, conv::string(cell));
            }
            janet_array_push(rows, janet_wrap_array(r));
        }
        janet_table_put(tbl, conv::keyword("headers"), janet_wrap_array(headers));
        janet_table_put(tbl, conv::keyword("rows"), janet_wrap_array(rows));
        janet_wrap_table(tbl)
    })
}

/// `(preview/render-markdown text)` → HTML string
unsafe extern "C-unwind" fn c_preview_render_markdown(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|_ed| unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return conv::string("");
        };
        conv::string(&render_markdown_preview(&text))
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"preview/register".as_ptr(),
            cfun: Some(c_preview_register),
            documentation: c"(preview/register spec)\nRegister a custom non-text viewer for file extensions.".as_ptr(),
        },
        JanetReg {
            name: c"preview/viewer-for-path".as_ptr(),
            cfun: Some(c_preview_viewer_for_path),
            documentation: c"(preview/viewer-for-path path)\nResolve the custom viewer registered for path.".as_ptr(),
        },
        JanetReg {
            name: c"preview/open".as_ptr(),
            cfun: Some(c_preview_open),
            documentation: c"(preview/open spec)\nOpen a live preview or custom viewer session.".as_ptr(),
        },
        JanetReg {
            name: c"preview/close".as_ptr(),
            cfun: Some(c_preview_close),
            documentation: c"(preview/close id)\nClose a preview session by id.".as_ptr(),
        },
        JanetReg {
            name: c"preview/list".as_ptr(),
            cfun: Some(c_preview_list),
            documentation: c"(preview/list)\nList all open preview sessions.".as_ptr(),
        },
        JanetReg {
            name: c"preview/set-viewport".as_ptr(),
            cfun: Some(c_preview_set_viewport),
            documentation: c"(preview/set-viewport id preset)\nSet preview viewport preset (desktop, tablet, mobile).".as_ptr(),
        },
        JanetReg {
            name: c"preview/detect-url".as_ptr(),
            cfun: Some(c_preview_detect_url),
            documentation: c"(preview/detect-url line)\nDetect a local dev-server URL in a log line.".as_ptr(),
        },
        JanetReg {
            name: c"preview/parse-csv".as_ptr(),
            cfun: Some(c_preview_parse_csv),
            documentation: c"(preview/parse-csv text &opt max-rows)\nParse CSV/TSV text into headers and rows.".as_ptr(),
        },
        JanetReg {
            name: c"preview/render-markdown".as_ptr(),
            cfun: Some(c_preview_render_markdown),
            documentation: c"(preview/render-markdown text)\nRender Markdown (with Mermaid blocks) to HTML.".as_ptr(),
        },
    ]
}
