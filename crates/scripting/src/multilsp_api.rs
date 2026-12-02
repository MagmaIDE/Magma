//! Janet API — Multi-LSP buffer attachment and Tree-sitter language injections.

use evil_janet::*;

use super::conv;
use super::with_editor;

/// `(lsp/attach-buffer buf-id language-id)` → `:ok`
///
/// Attach an additional language server to a buffer so multiple servers
/// (e.g. `tsserver` + `tailwindcss` + `eslint`) can serve one file.
unsafe extern "C-unwind" fn c_lsp_attach_buffer(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0) else {
            conv::signal_err("lsp/attach-buffer: buf-id required");
        };
        let Some(lang) = conv::get_str(argc, argv, 1) else {
            conv::signal_err("lsp/attach-buffer: language-id required");
        };
        ed.lsp.attach_buffer_language(buf_id as usize, &lang);
        conv::keyword("ok")
    })
}

/// `(lsp/detach-buffer buf-id language-id)` → `:ok`
unsafe extern "C-unwind" fn c_lsp_detach_buffer(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0) else {
            conv::signal_err("lsp/detach-buffer: buf-id required");
        };
        let Some(lang) = conv::get_str(argc, argv, 1) else {
            conv::signal_err("lsp/detach-buffer: language-id required");
        };
        ed.lsp.detach_buffer_language(buf_id as usize, &lang);
        conv::keyword("ok")
    })
}

/// `(lsp/buffer-servers buf-id)` → array of language-id strings
unsafe extern "C-unwind" fn c_lsp_buffer_servers(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let langs = ed.lsp.languages_for_buffer(buf_id as usize);
        let arr = janet_array(langs.len() as i32);
        for lang in &langs {
            janet_array_push(arr, conv::string(lang));
        }
        janet_wrap_array(arr)
    })
}

/// `(ts/register-injection host-language query-string)` → `:ok`
unsafe extern "C-unwind" fn c_ts_register_injection(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(lang) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("ts/register-injection: host-language required");
        };
        let Some(query) = conv::get_str(argc, argv, 1) else {
            conv::signal_err("ts/register-injection: query required");
        };
        ed.integrations.ts_injections.register(&lang, query);
        conv::keyword("ok")
    })
}

/// `(ts/injections buf-id &opt host-language)` → array of `{:start :end :language}` tables
unsafe extern "C-unwind" fn c_ts_injections(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let key = buf_id as usize;
        let host_lang = conv::get_opt_str(argc, argv, 1)
            .flatten()
            .or_else(|| ed.ts_languages.get(&key).cloned())
            .unwrap_or_default();
        let Some(arc) = ed.buffers.get(key) else {
            return janet_wrap_array(janet_array(0));
        };
        let text = {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            buf.slice(0, buf.len()).to_string()
        };
        let ranges = ed.integrations.ts_injections.extract(&host_lang, &text);
        let arr = janet_array(ranges.len() as i32);
        for r in ranges {
            let tbl = janet_table(3);
            janet_table_put(
                tbl,
                conv::keyword("start"),
                conv::integer(r.start_byte as i32),
            );
            janet_table_put(tbl, conv::keyword("end"), conv::integer(r.end_byte as i32));
            janet_table_put(tbl, conv::keyword("language"), conv::string(&r.language));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"lsp/attach-buffer".as_ptr(),
            cfun: Some(c_lsp_attach_buffer),
            documentation: c"(lsp/attach-buffer buf-id language-id)\nAttach a language server to a buffer.".as_ptr(),
        },
        JanetReg {
            name: c"lsp/detach-buffer".as_ptr(),
            cfun: Some(c_lsp_detach_buffer),
            documentation: c"(lsp/detach-buffer buf-id language-id)\nDetach a language server from a buffer.".as_ptr(),
        },
        JanetReg {
            name: c"lsp/buffer-servers".as_ptr(),
            cfun: Some(c_lsp_buffer_servers),
            documentation: c"(lsp/buffer-servers buf-id)\nList language server ids attached to a buffer.".as_ptr(),
        },
        JanetReg {
            name: c"ts/register-injection".as_ptr(),
            cfun: Some(c_ts_register_injection),
            documentation: c"(ts/register-injection host-language query)\nRegister a tree-sitter injection query for a host language.".as_ptr(),
        },
        JanetReg {
            name: c"ts/injections".as_ptr(),
            cfun: Some(c_ts_injections),
            documentation: c"(ts/injections buf-id &opt host-language)\nExtract embedded language ranges inside a buffer.".as_ptr(),
        },
    ]
}
