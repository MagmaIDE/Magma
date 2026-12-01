//! Janet API for plugin-contributed tool windows and sidebar panels:
//!   (ui/register-tool-window id title side &opt icon) → :ok
//!   (ui/unregister-tool-window id)                    → bool
//!   (ui/tool-window-set-items id items)               → integer
//!   (ui/tool-window-list)                             → array of tables

use super::conv;
use super::extension_api::{check_capability, execute_host, record_if_plugin};
use super::with_editor;
use evil_janet::*;
use kernel::extension::Capability;
use kernel::plugin_host::HostRequest;
use kernel::state::contributions::Contribution;
use kernel::state::tool_windows::{PanelContent, ToolWindowItem, ToolWindowSide};

unsafe fn janet_to_str(val: Janet) -> Option<String> {
    unsafe {
        if janet_checktype(val, JanetType_JANET_STRING) != 0 {
            let s = janet_unwrap_string(val);
            if !s.is_null() {
                return Some(
                    std::ffi::CStr::from_ptr(s as *const std::ffi::c_char)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        if janet_checktype(val, JanetType_JANET_KEYWORD) != 0 {
            let s = janet_unwrap_keyword(val);
            if !s.is_null() {
                return Some(
                    std::ffi::CStr::from_ptr(s as *const std::ffi::c_char)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        None
    }
}

unsafe fn janet_to_usize(val: Janet) -> Option<usize> {
    unsafe {
        if janet_checktype(val, JanetType_JANET_NUMBER) != 0 {
            Some(janet_unwrap_number(val).max(0.0) as usize)
        } else {
            None
        }
    }
}

unsafe fn janet_seq_items(val: Janet) -> Vec<Janet> {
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

/// `(ui/register-tool-window id title side &opt icon)` → `:ok`
unsafe extern "C-unwind" fn c_ui_register_tool_window(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(id) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("ui/register-tool-window requires id")
        };
        let Some(title) = conv::get_str(argc, argv, 1) else {
            conv::signal_err("ui/register-tool-window requires title")
        };
        let side_str = conv::get_str(argc, argv, 2).unwrap_or_else(|| "bottom".to_string());
        let icon = conv::get_str(argc, argv, 3).unwrap_or_default();
        if let Err(e) = execute_host(
            ed,
            HostRequest::RegisterToolWindow {
                id: id.clone(),
                title,
                side: ToolWindowSide::parse(&side_str),
                icon,
            },
        ) {
            conv::signal_err(&format!("ui/register-tool-window: {e}"));
        }
        record_if_plugin(ed, Contribution::ToolWindow(id));
        conv::keyword("ok")
    })
}

/// `(ui/unregister-tool-window id)` → bool
unsafe extern "C-unwind" fn c_ui_unregister_tool_window(argc: i32, argv: *mut Janet) -> Janet {
    if !check_capability(&Capability::EditorAccess) {
        conv::signal_err("ui/unregister-tool-window requires the EditorAccess capability");
    }
    with_editor(|ed| unsafe {
        let Some(id) = conv::get_str(argc, argv, 0) else {
            return conv::boolean(false);
        };
        let removed = ed.tool_windows.unregister(&id);
        if removed {
            ed.frame_dirty = true;
        }
        conv::boolean(removed)
    })
}

/// `(ui/tool-window-set-items id items)` → integer
/// Each item is `[label &opt detail path line command]`.
unsafe extern "C-unwind" fn c_ui_tool_window_set_items(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(id) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("ui/tool-window-set-items requires id")
        };
        let raw_list = if argc >= 2 {
            janet_seq_items(*argv.add(1))
        } else {
            Vec::new()
        };
        let mut items = Vec::with_capacity(raw_list.len());
        for entry in raw_list {
            let fields = janet_seq_items(entry);
            let Some(label) = fields.first().and_then(|&v| janet_to_str(v)) else {
                continue;
            };
            let detail = fields
                .get(1)
                .and_then(|&v| janet_to_str(v))
                .unwrap_or_default();
            let path = fields.get(2).and_then(|&v| janet_to_str(v));
            let line = fields.get(3).and_then(|&v| janet_to_usize(v));
            let command = fields.get(4).and_then(|&v| janet_to_str(v));
            items.push(ToolWindowItem {
                label,
                detail,
                path,
                line,
                command,
            });
        }
        let count = items.len();
        match execute_host(
            ed,
            HostRequest::UpdateToolWindow {
                id,
                content: PanelContent::List(items),
            },
        ) {
            Ok(_) => conv::integer(count as i32),
            Err(kernel::plugin_host::HostError::NotFound(_)) => conv::integer(0),
            Err(e) => conv::signal_err(&format!("ui/tool-window-set-items: {e}")),
        }
    })
}

/// `(ui/tool-window-list)` → array of `{:id :title :side :icon :item-count :visible}`
unsafe extern "C-unwind" fn c_ui_tool_window_list(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let panels = ed.tool_windows.list();
        let arr = janet_array(panels.len() as i32);
        for p in panels {
            let tbl = janet_table(6);
            janet_table_put(tbl, conv::keyword("id"), conv::string(&p.id));
            janet_table_put(tbl, conv::keyword("title"), conv::string(&p.title));
            janet_table_put(tbl, conv::keyword("side"), conv::keyword(p.side.as_str()));
            janet_table_put(tbl, conv::keyword("icon"), conv::string(&p.icon));
            janet_table_put(
                tbl,
                conv::keyword("item-count"),
                conv::integer(p.items.len() as i32),
            );
            janet_table_put(tbl, conv::keyword("visible"), conv::boolean(p.visible));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"ui/register-tool-window".as_ptr() as *const _,
            cfun: Some(
                c_ui_register_tool_window as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Register a declarative plugin tool window or sidebar panel".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"ui/unregister-tool-window".as_ptr() as *const _,
            cfun: Some(
                c_ui_unregister_tool_window
                    as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Remove a plugin tool window by id".as_ptr() as *const _,
        },
        JanetReg {
            name: c"ui/tool-window-set-items".as_ptr() as *const _,
            cfun: Some(
                c_ui_tool_window_set_items as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Replace the structured items displayed in a plugin tool window"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"ui/tool-window-list".as_ptr() as *const _,
            cfun: Some(
                c_ui_tool_window_list as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Return metadata tables for all registered plugin tool windows"
                .as_ptr() as *const _,
        },
    ]
}
