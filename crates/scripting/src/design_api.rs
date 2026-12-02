//! Janet API — inline color swatches, design token parsing, and `.env` masking/profiles.

use evil_janet::*;
use kernel::state::design::{
    env_map, mask_env_text, parse_design_tokens, parse_env_file, scan_colors,
};

use super::conv;
use super::with_editor;

/// `(design/scan-colors buf-id)` → array of `{:start :end :r :g :b :a :raw}`
unsafe extern "C-unwind" fn c_scan_colors(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let Some(arc) = ed.buffers.get(buf_id as usize) else {
            return janet_wrap_array(janet_array(0));
        };
        let text = {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            buf.slice(0, buf.len()).to_string()
        };
        let swatches = scan_colors(&text);
        let arr = janet_array(swatches.len() as i32);
        for s in swatches {
            let tbl = janet_table(7);
            janet_table_put(
                tbl,
                conv::keyword("start"),
                conv::integer(s.start_byte as i32),
            );
            janet_table_put(tbl, conv::keyword("end"), conv::integer(s.end_byte as i32));
            janet_table_put(tbl, conv::keyword("r"), conv::integer(s.r as i32));
            janet_table_put(tbl, conv::keyword("g"), conv::integer(s.g as i32));
            janet_table_put(tbl, conv::keyword("b"), conv::integer(s.b as i32));
            janet_table_put(tbl, conv::keyword("a"), conv::integer(s.a as i32));
            janet_table_put(tbl, conv::keyword("raw"), conv::string(&s.raw));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

/// `(design/parse-tokens text)` → array of `{:name :type :value}`
unsafe extern "C-unwind" fn c_parse_tokens(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|_ed| unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let tokens = parse_design_tokens(&text);
        let arr = janet_array(tokens.len() as i32);
        for t in tokens {
            let tbl = janet_table(3);
            janet_table_put(tbl, conv::keyword("name"), conv::string(&t.name));
            janet_table_put(tbl, conv::keyword("type"), conv::string(&t.token_type));
            janet_table_put(tbl, conv::keyword("value"), conv::string(&t.value));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

/// `(env/parse text)` → array of `{:key :value :value-start :value-end}`
unsafe extern "C-unwind" fn c_env_parse(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|_ed| unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let entries = parse_env_file(&text);
        let arr = janet_array(entries.len() as i32);
        for e in entries {
            let tbl = janet_table(4);
            janet_table_put(tbl, conv::keyword("key"), conv::string(&e.key));
            janet_table_put(tbl, conv::keyword("value"), conv::string(&e.value));
            janet_table_put(
                tbl,
                conv::keyword("value-start"),
                conv::integer(e.value_start as i32),
            );
            janet_table_put(
                tbl,
                conv::keyword("value-end"),
                conv::integer(e.value_end as i32),
            );
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

/// `(env/mask text)` → masked string
unsafe extern "C-unwind" fn c_env_mask(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|_ed| unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return conv::string("");
        };
        conv::string(&mask_env_text(&text))
    })
}

/// `(env/load-into-run-config config-name env-path)` → integer count loaded
unsafe extern "C-unwind" fn c_env_load_into_run_config(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(cfg_name) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("env/load-into-run-config: config-name required");
        };
        let Some(path) = conv::get_str(argc, argv, 1) else {
            conv::signal_err("env/load-into-run-config: env-path required");
        };
        let raw = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => conv::signal_err(&format!("env/load-into-run-config: {e}")),
        };
        let Some(cfg) = ed
            .project_manager
            .run_configs
            .configs
            .iter_mut()
            .find(|c| c.name == cfg_name)
        else {
            conv::signal_err(&format!(
                "env/load-into-run-config: no config named {cfg_name:?}"
            ));
        };
        let vars = env_map(&raw);
        let count = vars.len();
        cfg.env.extend(vars);
        conv::integer(count as i32)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"design/scan-colors".as_ptr(),
            cfun: Some(c_scan_colors),
            documentation: c"(design/scan-colors buf-id)\nScan a buffer for hex and rgb/rgba color literals.".as_ptr(),
        },
        JanetReg {
            name: c"design/parse-tokens".as_ptr(),
            cfun: Some(c_parse_tokens),
            documentation: c"(design/parse-tokens text)\nParse W3C Design Tokens JSON or CSS custom properties.".as_ptr(),
        },
        JanetReg {
            name: c"env/parse".as_ptr(),
            cfun: Some(c_env_parse),
            documentation: c"(env/parse text)\nParse .env entries with value byte spans.".as_ptr(),
        },
        JanetReg {
            name: c"env/mask".as_ptr(),
            cfun: Some(c_env_mask),
            documentation: c"(env/mask text)\nMask secret values in .env content for safe display.".as_ptr(),
        },
        JanetReg {
            name: c"env/load-into-run-config".as_ptr(),
            cfun: Some(c_env_load_into_run_config),
            documentation: c"(env/load-into-run-config config-name env-path)\nLoad a .env file into a named run configuration.".as_ptr(),
        },
    ]
}
