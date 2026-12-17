//! Janet API — Remote workspaces (SSH, Devcontainers, WSL).

use evil_janet::*;

use super::conv;
use super::{with_editor, with_editor_try};

unsafe fn target_to_janet(t: &kernel::remote::RemoteTarget) -> Janet {
    unsafe {
        let tbl = janet_table(5);
        janet_table_put(tbl, conv::keyword("id"), conv::string(&t.id));
        janet_table_put(tbl, conv::keyword("label"), conv::string(&t.label));
        janet_table_put(
            tbl,
            conv::keyword("kind"),
            conv::string(t.kind.kind_name()),
        );
        janet_table_put(tbl, conv::keyword("root"), conv::string(&t.remote_root));
        janet_table_put(tbl, conv::keyword("connected"), conv::boolean(t.connected));
        janet_wrap_table(tbl)
    }
}

/// `(remote/connect uri)` → `{:id :label :kind :root :connected}`
unsafe extern "C-unwind" fn c_remote_connect(argc: i32, argv: *mut Janet) -> Janet {
    with_editor_try(|ed| unsafe {
        let uri = conv::get_str(argc, argv, 0)
            .ok_or_else(|| "remote/connect: uri required".to_string())?;
        let target = ed.remote.connect_uri(&uri)?;
        Ok(target_to_janet(&target))
    })
}

/// `(remote/disconnect &opt id)` → `:ok`
unsafe extern "C-unwind" fn c_remote_disconnect(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let id = conv::get_opt_str(argc, argv, 0).flatten();
        ed.remote.disconnect(id.as_deref());
        conv::keyword("ok")
    })
}

/// `(remote/active)` → `{:id :label :kind :root :connected}` or nil
unsafe extern "C-unwind" fn c_remote_active(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        match ed.remote.active() {
            Some(t) => target_to_janet(t),
            None => conv::nil(),
        }
    })
}

/// `(remote/list)` → array of remote target tables
unsafe extern "C-unwind" fn c_remote_list(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let list = ed.remote.list();
        let arr = janet_array(list.len() as i32);
        for t in list {
            janet_array_push(arr, target_to_janet(t));
        }
        janet_wrap_array(arr)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"remote/connect".as_ptr(),
            cfun: Some(c_remote_connect),
            documentation: c"(remote/connect uri)\nConnect to an SSH, devcontainer, or WSL remote workspace.".as_ptr(),
        },
        JanetReg {
            name: c"remote/disconnect".as_ptr(),
            cfun: Some(c_remote_disconnect),
            documentation: c"(remote/disconnect &opt id)\nDisconnect the active or specified remote workspace.".as_ptr(),
        },
        JanetReg {
            name: c"remote/active".as_ptr(),
            cfun: Some(c_remote_active),
            documentation: c"(remote/active)\nReturn the active remote workspace table, or nil.".as_ptr(),
        },
        JanetReg {
            name: c"remote/list".as_ptr(),
            cfun: Some(c_remote_list),
            documentation: c"(remote/list)\nList registered remote workspaces.".as_ptr(),
        },
    ]
}
