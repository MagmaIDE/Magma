//! Janet API for extended LSP navigation and document formatting.
//!
//! Split from `lsp_api.rs` to keep each file focused and within the size limit.

use super::conv;
use super::lsp_api::{focused_revision, request_at_cursor};
use super::with_editor;
use evil_janet::*;
use kernel::semantic::lsp_proto;

/// (lsp/type-definition language-id) → nil
unsafe extern "C-unwind" fn c_lsp_type_definition(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        request_at_cursor(
            ed,
            argc,
            argv,
            "textDocument/typeDefinition",
            |line, character| {
                serde_json::json!({
                    "textDocument": { "uri": "" },
                    "position": { "line": line, "character": character },
                })
            },
        );
        conv::nil()
    })
}

/// (lsp/implementation language-id) → nil
unsafe extern "C-unwind" fn c_lsp_implementation(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        request_at_cursor(
            ed,
            argc,
            argv,
            "textDocument/implementation",
            |line, character| {
                serde_json::json!({
                    "textDocument": { "uri": "" },
                    "position": { "line": line, "character": character },
                })
            },
        );
        conv::nil()
    })
}

/// (lsp/declaration language-id) → nil
unsafe extern "C-unwind" fn c_lsp_declaration(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        request_at_cursor(
            ed,
            argc,
            argv,
            "textDocument/declaration",
            |line, character| {
                serde_json::json!({
                    "textDocument": { "uri": "" },
                    "position": { "line": line, "character": character },
                })
            },
        );
        conv::nil()
    })
}

/// (lsp/formatting language-id &opt tab-size insert-spaces) → nil
unsafe extern "C-unwind" fn c_lsp_formatting(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(language) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(server) = ed.lsp.get(&language).cloned() else {
            return conv::nil();
        };
        let (buf_key, revision) = focused_revision(ed);
        let Some(arc) = ed.buffers.get(buf_key).cloned() else {
            return conv::nil();
        };
        let tab_size = conv::get_int(argc, argv, 1).unwrap_or(4).max(1) as u64;
        let insert_spaces = conv::get_bool(argc, argv, 2).unwrap_or(true);
        let uri = {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            match buf.path.as_deref() {
                Some(p) => lsp_proto::path_to_uri(p),
                None => format!("untitled:{}", buf.name),
            }
        };
        let params = serde_json::json!({
            "textDocument": { "uri": uri },
            "options": {
                "tabSize": tab_size,
                "insertSpaces": insert_spaces,
            },
        });
        server.request("textDocument/formatting", params, buf_key, revision);
        conv::nil()
    })
}

/// (lsp/document-symbols language-id) → nil
unsafe extern "C-unwind" fn c_lsp_document_symbols(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(language) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(server) = ed.lsp.get(&language).cloned() else {
            return conv::nil();
        };
        let (buf_key, revision) = focused_revision(ed);
        let Some(arc) = ed.buffers.get(buf_key).cloned() else {
            return conv::nil();
        };
        let uri = {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            match buf.path.as_deref() {
                Some(p) => lsp_proto::path_to_uri(p),
                None => format!("untitled:{}", buf.name),
            }
        };
        let params = serde_json::json!({
            "textDocument": { "uri": uri },
        });
        server.request("textDocument/documentSymbol", params, buf_key, revision);
        conv::nil()
    })
}

/// (lsp/apply-text-edits edits-json &opt buf-id) → nil
unsafe extern "C-unwind" fn c_lsp_apply_text_edits(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(edits_json) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let explicit_buf = conv::get_int(argc, argv, 1).map(|i| i.max(0) as usize);
        with_editor(|ed| {
            let Ok(json) = serde_json::from_str::<serde_json::Value>(&edits_json) else {
                return conv::nil();
            };
            let buf_key = explicit_buf.unwrap_or_else(|| kernel::input::focused_buffer_id(ed));
            kernel::semantic::edit_apply::apply_text_edits(ed, buf_key, &json);
            conv::nil()
        })
    }
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"lsp/type-definition".as_ptr() as *const _,
            cfun: Some(
                c_lsp_type_definition as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Request type definition at the cursor; response via lsp-definition"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"lsp/implementation".as_ptr() as *const _,
            cfun: Some(
                c_lsp_implementation as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation:
                c"Request implementations at the cursor; response via lsp-definition or lsp-references"
                    .as_ptr() as *const _,
        },
        JanetReg {
            name: c"lsp/declaration".as_ptr() as *const _,
            cfun: Some(c_lsp_declaration as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Request declaration at the cursor; response via lsp-definition"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"lsp/document-symbols".as_ptr() as *const _,
            cfun: Some(
                c_lsp_document_symbols as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation:
                c"Request document symbols for the focused buffer; populates the Outline panel"
                    .as_ptr() as *const _,
        },
        JanetReg {
            name: c"lsp/formatting".as_ptr() as *const _,
            cfun: Some(c_lsp_formatting as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Request document formatting; response via lsp-response"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"lsp/apply-text-edits".as_ptr() as *const _,
            cfun: Some(
                c_lsp_apply_text_edits as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Apply an LSP TextEdit[] JSON array to a buffer".as_ptr() as *const _,
        },
    ]
}
