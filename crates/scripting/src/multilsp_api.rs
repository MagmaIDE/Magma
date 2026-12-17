//! Janet API — Multi-LSP buffer attachment and Tree-sitter language injections.

use evil_janet::*;

use super::conv;
use super::{with_editor, with_editor_try};

/// `(lsp/attach-buffer buf-id language-id)` → `:ok`
///
/// Attach an additional language server to a buffer so multiple servers
/// (e.g. `tsserver` + `tailwindcss` + `eslint`) can serve one file.
unsafe extern "C-unwind" fn c_lsp_attach_buffer(argc: i32, argv: *mut Janet) -> Janet {
    with_editor_try(|ed| unsafe {
        let buf_id =
            conv::get_int(argc, argv, 0).ok_or_else(|| "lsp/attach-buffer: buf-id required".to_string())?;
        let lang = conv::get_str(argc, argv, 1)
            .ok_or_else(|| "lsp/attach-buffer: language-id required".to_string())?;
        ed.lsp.attach_buffer_language(buf_id as usize, &lang);
        Ok(conv::keyword("ok"))
    })
}

/// `(lsp/detach-buffer buf-id language-id)` → `:ok`
unsafe extern "C-unwind" fn c_lsp_detach_buffer(argc: i32, argv: *mut Janet) -> Janet {
    with_editor_try(|ed| unsafe {
        let buf_id =
            conv::get_int(argc, argv, 0).ok_or_else(|| "lsp/detach-buffer: buf-id required".to_string())?;
        let lang = conv::get_str(argc, argv, 1)
            .ok_or_else(|| "lsp/detach-buffer: language-id required".to_string())?;
        ed.lsp.detach_buffer_language(buf_id as usize, &lang);
        Ok(conv::keyword("ok"))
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
    with_editor_try(|ed| unsafe {
        let lang = conv::get_str(argc, argv, 0)
            .ok_or_else(|| "ts/register-injection: host-language required".to_string())?;
        let query = conv::get_str(argc, argv, 1)
            .ok_or_else(|| "ts/register-injection: query required".to_string())?;
        ed.integrations.ts_injections.register(&lang, query);
        Ok(conv::keyword("ok"))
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

unsafe fn extract_string_val(v: Janet) -> Option<String> {
    unsafe {
        if janet_checktype(v, JanetType_JANET_STRING) == 0
            && janet_checktype(v, JanetType_JANET_KEYWORD) == 0
        {
            return None;
        }
        let ptr = janet_unwrap_string(v);
        if ptr.is_null() {
            return None;
        }
        Some(
            std::ffi::CStr::from_ptr(ptr as *const std::ffi::c_char)
                .to_string_lossy()
                .into_owned(),
        )
    }
}

unsafe fn extract_query_map(val: Janet) -> std::collections::HashMap<String, String> {
    unsafe {
        let mut map = std::collections::HashMap::new();
        if janet_checktype(val, JanetType_JANET_TABLE) != 0 {
            let tbl = &*janet_unwrap_table(val);
            for i in 0..tbl.capacity {
                let kv = &*tbl.data.add(i as usize);
                if janet_checktype(kv.key, JanetType_JANET_NIL) != 0 {
                    continue;
                }
                if let (Some(k), Some(v)) =
                    (extract_string_val(kv.key), extract_string_val(kv.value))
                {
                    let lang = k.strip_suffix("-mode").unwrap_or(&k).to_string();
                    map.insert(lang, v);
                }
            }
        } else if janet_checktype(val, JanetType_JANET_STRUCT) != 0 {
            let st = janet_unwrap_struct(val);
            let head = &*janet_struct_head(st);
            for i in 0..head.capacity as usize {
                let kv = &*st.add(i);
                if janet_checktype(kv.key, JanetType_JANET_NIL) != 0 {
                    continue;
                }
                if let (Some(k), Some(v)) =
                    (extract_string_val(kv.key), extract_string_val(kv.value))
                {
                    let lang = k.strip_suffix("-mode").unwrap_or(&k).to_string();
                    map.insert(lang, v);
                }
            }
        }
        map
    }
}

/// `(ts/highlight-injections buf-id child-queries &opt host-language)` → array of `[start end scope]`
unsafe extern "C-unwind" fn c_ts_highlight_injections(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let key = buf_id as usize;
        let host_lang = conv::get_opt_str(argc, argv, 2)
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
        let child_queries = if argc >= 2 {
            extract_query_map(*argv.add(1))
        } else {
            std::collections::HashMap::new()
        };
        let ranges = ed.integrations.ts_injections.extract(&host_lang, &text);
        let mut out = Vec::new();
        for range in ranges {
            let Some(child_q) = child_queries.get(&range.language) else {
                continue;
            };
            if range.end_byte > text.len() || range.start_byte >= range.end_byte {
                continue;
            }
            let slice = &text[range.start_byte..range.end_byte];
            if let Some(caps) =
                kernel::semantic::ts_registry::run_query(&range.language, slice, child_q)
            {
                for (s, e, scope) in caps {
                    out.push((range.start_byte + s, range.start_byte + e, scope));
                }
            }
        }
        out.sort_by_key(|(s, e, _)| (*s, *e));
        let arr = janet_array(out.len() as i32);
        for (s, e, scope) in out {
            let tuple_elems = [
                conv::integer(s as i32),
                conv::integer(e as i32),
                conv::string(&scope),
            ];
            janet_array_push(arr, janet_wrap_tuple(janet_tuple_n(tuple_elems.as_ptr(), 3)));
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
        JanetReg {
            name: c"ts/highlight-injections".as_ptr(),
            cfun: Some(c_ts_highlight_injections),
            documentation: c"(ts/highlight-injections buf-id child-queries &opt host-language)\nHighlight embedded language ranges inside a buffer.".as_ptr(),
        },
    ]
}
