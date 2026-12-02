//! Janet API for declarative HTTP/JSON database providers (M9).
//!
//! Registered C functions:
//!   (db/provider-register json-def) → true
//!   (db/provider-unregister id)     → bool
//!   (db/provider-list)              → array of provider tables
//!
//! Janet supplies declarative JSON descriptors only; Rust owns TLS, sockets,
//! credentials, and HTTP execution.

use super::conv;
use evil_janet::*;
use kernel::extension::Capability;

/// `(db/provider-register json-def)` → `true`
unsafe extern "C-unwind" fn c_db_provider_register(argc: i32, argv: *mut Janet) -> Janet {
    if !super::extension_api::check_capability(&Capability::Network) {
        conv::signal_err("db/provider-register: Network capability required");
    }
    let json = match unsafe { conv::get_str(argc, argv, 0) } {
        Some(v) => v,
        None => conv::signal_err("db/provider-register: JSON definition string required"),
    };
    let factory = match db::provider::HttpProviderFactory::from_json(&json) {
        Ok(f) => f,
        Err(e) => conv::signal_err(&format!("db/provider-register: {e}")),
    };
    if let Err(e) = db::provider::register_provider(Box::new(factory)) {
        conv::signal_err(&format!("db/provider-register: {e}"));
    }
    conv::boolean(true)
}

/// `(db/provider-unregister id)` → `bool`
unsafe extern "C-unwind" fn c_db_provider_unregister(argc: i32, argv: *mut Janet) -> Janet {
    if !super::extension_api::check_capability(&Capability::Network) {
        conv::signal_err("db/provider-unregister: Network capability required");
    }
    let id = match unsafe { conv::get_str(argc, argv, 0) } {
        Some(v) => v,
        None => conv::signal_err("db/provider-unregister: provider id string required"),
    };
    match db::provider::unregister_provider(&id) {
        Ok(removed) => conv::boolean(removed),
        Err(e) => conv::signal_err(&format!("db/provider-unregister: {e}")),
    }
}

/// `(db/provider-list)` → array of `@{:id … :label … :version … :category …}`
unsafe extern "C-unwind" fn c_db_provider_list(_argc: i32, _argv: *mut Janet) -> Janet {
    unsafe {
        let providers = db::provider::list_providers();
        let arr = janet_array(providers.len() as i32);
        for p in providers {
            let tbl = janet_table(4);
            janet_table_put(tbl, conv::keyword("id"), conv::string(p.id.as_str()));
            janet_table_put(tbl, conv::keyword("label"), conv::string(&p.label));
            janet_table_put(
                tbl,
                conv::keyword("version"),
                conv::integer(p.version as i32),
            );
            let cat = serde_json::to_value(p.category)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_else(|| "generic".to_string());
            janet_table_put(tbl, conv::keyword("category"), conv::string(&cat));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    }
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"db/provider-register".as_ptr() as *const _,
            cfun: Some(
                c_db_provider_register as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation:
                c"Validate and register a declarative HTTP/JSON database provider from JSON."
                    .as_ptr() as *const _,
        },
        JanetReg {
            name: c"db/provider-unregister".as_ptr() as *const _,
            cfun: Some(
                c_db_provider_unregister as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Unregister a dynamically registered database provider by id.".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"db/provider-list".as_ptr() as *const _,
            cfun: Some(c_db_provider_list as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"List registered database provider descriptors.".as_ptr() as *const _,
        },
    ]
}
