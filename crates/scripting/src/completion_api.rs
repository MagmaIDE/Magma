//! Janet API for in-process completion contributors and quick-fix / intention menus.
//!
//!   (completion/publish items &opt prefix) → count
//!   (quickfix/open buf-id actions)         → count

use super::conv;
use super::with_editor;
use evil_janet::*;
use kernel::completion::MAX_ITEMS;
use kernel::state::completion::CompletionItem;
use kernel::state::overlay::{CodeAction, QuickfixMenu};

unsafe fn janet_to_str(val: Janet) -> Option<String> {
    unsafe {
        let ty = janet_type(val);
        if ty == JanetType_JANET_STRING || ty == JanetType_JANET_KEYWORD {
            let ptr = janet_unwrap_string(val);
            if !ptr.is_null() {
                return Some(
                    std::ffi::CStr::from_ptr(ptr as *const std::ffi::c_char)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        None
    }
}

unsafe fn dict_str(dict: Janet, key: &str) -> Option<String> {
    unsafe {
        let v = janet_get(dict, conv::keyword(key));
        if janet_checktype(v, JanetType_JANET_NIL) != 0 {
            let v2 = janet_get(dict, conv::string(key));
            return janet_to_str(v2);
        }
        janet_to_str(v)
    }
}

unsafe fn dict_bool(dict: Janet, key: &str) -> bool {
    unsafe {
        let v = janet_get(dict, conv::keyword(key));
        janet_checktype(v, JanetType_JANET_BOOLEAN) != 0 && janet_unwrap_boolean(v) != 0
    }
}

unsafe fn seq_items(val: Janet) -> Vec<Janet> {
    unsafe {
        let mut items: *const Janet = std::ptr::null();
        let mut len: i32 = 0;
        if janet_indexed_view(val, &mut items, &mut len) != 0 && !items.is_null() && len > 0 {
            std::slice::from_raw_parts(items, len as usize).to_vec()
        } else {
            Vec::new()
        }
    }
}

unsafe fn parse_completion_item(val: Janet) -> Option<CompletionItem> {
    unsafe {
        if let Some(word) = janet_to_str(val) {
            return Some(CompletionItem::word(word));
        }
        let ty = janet_type(val);
        if ty != JanetType_JANET_TABLE && ty != JanetType_JANET_STRUCT {
            return None;
        }
        let label = dict_str(val, "label")?;
        let insert = dict_str(val, "insert").unwrap_or_else(|| label.clone());
        Some(CompletionItem {
            label,
            kind: dict_str(val, "kind").unwrap_or_default(),
            detail: dict_str(val, "detail").unwrap_or_default(),
            insert,
            filter: dict_str(val, "filter").unwrap_or_default(),
            docs: dict_str(val, "docs").unwrap_or_default(),
            is_snippet: dict_bool(val, "snippet"),
        })
    }
}

/// `(completion/publish items &opt prefix)` → count
unsafe extern "C-unwind" fn c_completion_publish(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        if argc < 1 {
            return conv::integer(0);
        }
        let raw = seq_items(*argv);
        let items: Vec<CompletionItem> = raw
            .into_iter()
            .filter_map(|v| parse_completion_item(v))
            .collect();
        if items.is_empty() {
            return conv::integer(0);
        }
        if let Some(p) = conv::get_str(argc, argv, 1) {
            ed.completion.prefix = p;
        }
        if ed.completion.visible {
            let before = ed.completion.items.len();
            kernel::completion_lsp::merge_lsp_items(ed, items);
            ed.frame_dirty = true;
            return conv::integer(ed.completion.items.len().max(before) as i32);
        }
        let prefix = ed.completion.prefix.to_lowercase();
        let mut filtered: Vec<CompletionItem> = items
            .into_iter()
            .filter(|i| {
                let target = if i.filter.is_empty() {
                    &i.label
                } else {
                    &i.filter
                };
                prefix.is_empty() || target.to_lowercase().starts_with(&prefix)
            })
            .take(MAX_ITEMS)
            .collect();
        if filtered.is_empty() {
            return conv::integer(0);
        }
        let count = filtered.len() as i32;
        ed.completion.items.clear();
        ed.completion.items.append(&mut filtered);
        ed.completion.idx = 0;
        ed.completion.visible = true;
        ed.frame_dirty = true;
        conv::integer(count)
    })
}

/// `(quickfix/open buf-id actions)` → count
unsafe extern "C-unwind" fn c_quickfix_open(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0).map(|n| n as usize) else {
            return conv::integer(0);
        };
        if argc < 2 {
            return conv::integer(0);
        }
        let raw = seq_items(*argv.add(1));
        let mut actions = Vec::with_capacity(raw.len());
        for entry in raw {
            let ty = janet_type(entry);
            if ty != JanetType_JANET_TABLE && ty != JanetType_JANET_STRUCT {
                continue;
            }
            let Some(title) = dict_str(entry, "title") else {
                continue;
            };
            let kind = dict_str(entry, "kind").unwrap_or_else(|| "quickfix".to_string());
            let edit_json = dict_str(entry, "edit");
            let action_id = dict_str(entry, "id");
            actions.push(CodeAction {
                title,
                kind,
                edit_json,
                action_id,
            });
        }
        let count = actions.len() as i32;
        if actions.is_empty() {
            ed.chrome.quickfix_menu = None;
        } else {
            ed.chrome.quickfix_menu = Some(QuickfixMenu {
                buf_key: buf_id,
                items: actions,
                idx: 0,
            });
            ed.frame_dirty = true;
        }
        conv::integer(count)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"completion/publish".as_ptr() as *const _,
            cfun: Some(
                c_completion_publish as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Publish Janet-contributed completion items into the active completion popup"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"quickfix/open".as_ptr() as *const _,
            cfun: Some(c_quickfix_open as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Open the quick-fix picker for a buffer with Janet-provided code actions"
                .as_ptr() as *const _,
        },
    ]
}
