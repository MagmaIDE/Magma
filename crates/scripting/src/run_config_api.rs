//! Janet API — run-config contribution and option customization.
//!
//! Language plugins register their build/test/run launch definitions here
//! instead of the editor hard-coding per-language commands.

use super::conv;
use super::jtable;
use super::with_editor;
use evil_janet::*;
use kernel::run_config::RunConfig;

/// `(run-config/register name command &opt args cwd debuggable build-before toolchain options)` → `:ok`
///
/// Add or replace a named run configuration.  `args` is an array of
/// strings; `cwd` may be nil (project root); `build-before` names another
/// config to complete first; `toolchain` associates a toolchain id; `options`
/// is a table/struct of string key → string value option overrides.
unsafe extern "C-unwind" fn c_run_config_register(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        if argc < 2 {
            conv::signal_err("run-config/register: name and command required");
        }
        let name = match conv::get_str(argc, argv, 0) {
            Some(s) => s,
            None => conv::signal_err("run-config/register: name must be a string"),
        };
        let command = match conv::get_str(argc, argv, 1) {
            Some(s) => s,
            None => conv::signal_err("run-config/register: command must be a string"),
        };
        let mut options = std::collections::HashMap::new();
        if argc > 7 {
            let opt_val = *argv.add(7);
            if jtable::is_spec(opt_val) {
                for (k, v) in jtable::string_spec_entries(opt_val) {
                    let mut val_argv = v;
                    if let Some(val) = conv::get_str(1, &mut val_argv, 0) {
                        options.insert(k, val);
                    }
                }
            }
        }
        let cfg = RunConfig {
            name,
            command,
            args: conv::get_str_array(argc, argv, 2).unwrap_or_default(),
            cwd: conv::get_opt_str(argc, argv, 3).flatten(),
            env: std::collections::HashMap::new(),
            build_before_run: conv::get_opt_str(argc, argv, 5).flatten(),
            debuggable: conv::get_bool(argc, argv, 4).unwrap_or(false),
            toolchain: conv::get_opt_str(argc, argv, 6).flatten(),
            options,
        };
        ed.project_manager.run_configs.upsert(cfg);
        conv::keyword("ok")
    })
}

/// `(run-config/set-option name key value)` → `:ok`
///
/// Set or clear (when `value` is nil or empty) a single option override on a
/// named run configuration.
unsafe extern "C-unwind" fn c_run_config_set_option(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        if argc < 3 {
            conv::signal_err("run-config/set-option: name, key, and value required");
        }
        let Some(name) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("run-config/set-option: name must be a string");
        };
        let Some(key) = conv::get_str(argc, argv, 1) else {
            conv::signal_err("run-config/set-option: key must be a string");
        };
        let value = conv::get_opt_str(argc, argv, 2).flatten();
        let Some(cfg) = ed
            .project_manager
            .run_configs
            .configs
            .iter_mut()
            .find(|c| c.name == name)
        else {
            conv::signal_err(&format!("run-config/set-option: no config named {name:?}"));
        };
        match value {
            Some(v) if !v.is_empty() => {
                cfg.options.insert(key, v);
            }
            _ => {
                cfg.options.remove(&key);
            }
        }
        conv::keyword("ok")
    })
}

/// `(run-config/get name)` → table or nil
///
/// Return a table describing a named run configuration, including its
/// `:toolchain` and `:options` map, or nil if absent.
unsafe extern "C-unwind" fn c_run_config_get(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(name) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(cfg) = ed.project_manager.run_configs.named(&name) else {
            return conv::nil();
        };
        let tbl = janet_wrap_table(janet_table(9));
        let t = janet_unwrap_table(tbl);
        janet_table_put(t, conv::keyword("name"), conv::string(&cfg.name));
        janet_table_put(t, conv::keyword("command"), conv::string(&cfg.command));
        let args = janet_array(cfg.args.len().max(1) as i32);
        for a in &cfg.args {
            janet_array_push(args, conv::string(a));
        }
        janet_table_put(t, conv::keyword("args"), janet_wrap_array(args));
        janet_table_put(
            t,
            conv::keyword("cwd"),
            cfg.cwd
                .as_deref()
                .map(conv::string)
                .unwrap_or_else(conv::nil),
        );
        janet_table_put(
            t,
            conv::keyword("debuggable"),
            conv::boolean(cfg.debuggable),
        );
        janet_table_put(
            t,
            conv::keyword("build-before"),
            cfg.build_before_run
                .as_deref()
                .map(conv::string)
                .unwrap_or_else(conv::nil),
        );
        janet_table_put(
            t,
            conv::keyword("toolchain"),
            cfg.toolchain
                .as_deref()
                .map(conv::string)
                .unwrap_or_else(conv::nil),
        );
        let opts = janet_wrap_table(janet_table(cfg.options.len().max(1) as i32));
        let o = janet_unwrap_table(opts);
        for (k, v) in &cfg.options {
            janet_table_put(o, conv::string(k), conv::string(v));
        }
        janet_table_put(t, conv::keyword("options"), opts);
        tbl
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"run-config/register".as_ptr() as *const _,
            cfun: Some(
                c_run_config_register as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Register a named run configuration: name command &opt args cwd debuggable build-before toolchain options"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"run-config/set-option".as_ptr() as *const _,
            cfun: Some(
                c_run_config_set_option as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Set or clear a single option override on a named run configuration: name key value"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"run-config/get".as_ptr() as *const _,
            cfun: Some(
                c_run_config_get as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Return a table describing a named run configuration, or nil if absent"
                .as_ptr() as *const _,
        },
    ]
}
