//! Plugin marketplace Janet API — registry catalog queries and async
//! install/update/uninstall/unregister primitives.

use super::conv;
use super::extension_api::current_caller;
use super::with_editor;
use evil_janet::*;
use kernel::state::plugin_marketplace;

fn require_core(fn_name: &str) {
    if !matches!(current_caller(), kernel::plugin_host::PluginCaller::Core) {
        conv::signal_err(&format!("{fn_name}: only Core context may manage plugins"));
    }
}

/// `(plugin/unregister name)` → `:ok` or `:error`
unsafe extern "C-unwind" fn c_plugin_unregister(argc: i32, argv: *mut Janet) -> Janet {
    require_core("plugin/unregister");
    with_editor(|ed| {
        let Some(name) = (unsafe { conv::get_str(argc, argv, 0) }) else {
            return conv::keyword("error");
        };
        ed.extension_registry.unregister(&name);
        if ed.plugin_registry.unregister(&name) {
            ed.plugin_marketplace.bump();
            conv::keyword("ok")
        } else {
            conv::keyword("error")
        }
    })
}

/// `(plugin/refresh-registry)` → `:ok`
unsafe extern "C-unwind" fn c_plugin_refresh_registry(_argc: i32, _argv: *mut Janet) -> Janet {
    require_core("plugin/refresh-registry");
    with_editor(|ed| {
        plugin_marketplace::start_refresh(ed);
        conv::keyword("ok")
    })
}

/// `(plugin/catalog)` → array of catalog entry tables
unsafe extern "C-unwind" fn c_plugin_catalog(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let entries = ed.plugin_marketplace.entries.clone();
        let arr = janet_wrap_array(janet_array(entries.len() as i32));
        for entry in &entries {
            let tbl = janet_wrap_table(janet_table(12));
            let t = janet_unwrap_table(tbl);
            janet_table_put(t, conv::keyword("name"), conv::string(&entry.name));
            janet_table_put(t, conv::keyword("version"), conv::string(&entry.version));
            janet_table_put(
                t,
                conv::keyword("description"),
                conv::string(&entry.description),
            );
            janet_table_put(t, conv::keyword("category"), conv::string(&entry.category));
            janet_table_put(t, conv::keyword("author"), conv::string(&entry.author));
            janet_table_put(t, conv::keyword("repo"), conv::string(&entry.repo));
            janet_table_put(t, conv::keyword("homepage"), conv::string(&entry.homepage));
            janet_table_put(t, conv::keyword("core"), conv::boolean(entry.core));
            janet_table_put(t, conv::keyword("tags"), str_array(&entry.tags));
            janet_table_put(t, conv::keyword("languages"), str_array(&entry.languages));
            janet_table_put(t, conv::keyword("extensions"), str_array(&entry.extensions));
            janet_table_put(
                t,
                conv::keyword("capabilities"),
                str_array(&entry.capabilities),
            );
            janet_array_push(janet_unwrap_array(arr), tbl);
        }
        arr
    })
}

unsafe fn str_array(items: &[String]) -> Janet {
    unsafe {
        let arr = janet_wrap_array(janet_array(items.len() as i32));
        for item in items {
            janet_array_push(janet_unwrap_array(arr), conv::string(item));
        }
        arr
    }
}

/// `(plugin/install-async source &opt name)` → `:ok` or error string
unsafe extern "C-unwind" fn c_plugin_install_async(argc: i32, argv: *mut Janet) -> Janet {
    require_core("plugin/install-async");
    let Some(source) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("plugin/install-async: repository URL string required");
    };
    let name_hint = unsafe { conv::get_str(argc, argv, 1) };
    with_editor(|ed| match plugin_marketplace::start_install(ed, source, name_hint) {
        Ok(()) => conv::keyword("ok"),
        Err(e) => conv::string(&e),
    })
}

/// `(plugin/update name)` → `:ok` or error string
unsafe extern "C-unwind" fn c_plugin_update(argc: i32, argv: *mut Janet) -> Janet {
    require_core("plugin/update");
    let Some(name) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("plugin/update: plugin name string required");
    };
    with_editor(|ed| match plugin_marketplace::start_update(ed, name) {
        Ok(()) => conv::keyword("ok"),
        Err(e) => conv::string(&e),
    })
}

/// `(plugin/uninstall name)` → `:ok` or error string
unsafe extern "C-unwind" fn c_plugin_uninstall(argc: i32, argv: *mut Janet) -> Janet {
    require_core("plugin/uninstall");
    let Some(name) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("plugin/uninstall: plugin name string required");
    };
    with_editor(|ed| match plugin_marketplace::start_uninstall(ed, name) {
        Ok(()) => conv::keyword("ok"),
        Err(e) => conv::string(&e),
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"plugin/unregister".as_ptr() as *const _,
            cfun: Some(
                c_plugin_unregister as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Remove an unloaded plugin record from the registry; :ok or :error"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"plugin/refresh-registry".as_ptr() as *const _,
            cfun: Some(
                c_plugin_refresh_registry as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Fetch the remote plugin marketplace registry catalog asynchronously"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"plugin/catalog".as_ptr() as *const _,
            cfun: Some(c_plugin_catalog as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return cached plugin marketplace catalog entries as an array of tables"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"plugin/install-async".as_ptr() as *const _,
            cfun: Some(
                c_plugin_install_async as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation:
                c"Clone a plugin git repository asynchronously into the user plugins root"
                    .as_ptr() as *const _,
        },
        JanetReg {
            name: c"plugin/update".as_ptr() as *const _,
            cfun: Some(c_plugin_update as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Pull latest updates for an installed git-backed plugin".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"plugin/uninstall".as_ptr() as *const _,
            cfun: Some(c_plugin_uninstall as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Unload and remove an installed plugin from the user plugins root"
                .as_ptr() as *const _,
        },
    ]
}
