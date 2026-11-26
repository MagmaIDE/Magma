//! Janet API for the color-theme registry.
//!
//! Registered C functions:
//!   (theme/register spec)  → :ok
//!   (theme/list)           → array of tables
//!   (theme/resolve name)   → table or nil
//!
//! `theme/define` in builtins/theme.janet is the plugin-facing form: it
//! validates the spec and fills defaults before calling `theme/register`.
//! A theme registered while a plugin's entry script is evaluating carries
//! that plugin as owner, so unloading the plugin removes its themes.

use super::conv;
use super::extension_api::{current_context, ExecContext};
use super::jtable;
use super::with_editor;
use evil_janet::*;
use kernel::state::themes::{Palette, Rgb, Syntax, ThemeDef, ThemeMode, TerminalPalette};

/// One `[r g b]` array/tuple of 0-255 integers.
unsafe fn parse_rgb(v: Janet) -> Option<Rgb> {
    unsafe {
        let is_array = janet_checktype(v, JanetType_JANET_ARRAY) != 0;
        let is_tuple = janet_checktype(v, JanetType_JANET_TUPLE) != 0;
        if (!is_array && !is_tuple) || janet_length(v) != 3 {
            return None;
        }
        let elem = |i: usize| -> Option<u8> {
            let raw = if is_array {
                *(*janet_unwrap_array(v)).data.add(i)
            } else {
                *janet_unwrap_tuple(v).add(i)
            };
            conv::get_int_value(raw).map(|n| n.clamp(0, 255) as u8)
        };
        Some((elem(0)?, elem(1)?, elem(2)?))
    }
}

/// A required color: a missing or malformed one is a theme-authoring bug,
/// so fail loudly with the offending key named.
unsafe fn rgb(spec: Janet, key: &str) -> Rgb {
    unsafe {
        match parse_rgb(jtable::get(spec, key)) {
            Some(c) => c,
            None => conv::signal_err(&format!("theme/register: :{key} must be [r g b]")),
        }
    }
}

unsafe fn read_syntax(spec: Janet) -> Syntax {
    unsafe {
        let Some(s) = jtable::get_spec(spec, "syntax") else {
            conv::signal_err("theme/register: :syntax table required");
        };
        Syntax {
            keyword: rgb(s, "keyword"),
            string: rgb(s, "string"),
            comment: rgb(s, "comment"),
            type_: rgb(s, "type"),
            function: rgb(s, "function"),
            variable: rgb(s, "variable"),
            constant: rgb(s, "constant"),
            operator: rgb(s, "operator"),
            punctuation: rgb(s, "punctuation"),
            error: rgb(s, "error"),
            warning: rgb(s, "warning"),
        }
    }
}

unsafe fn read_terminal(spec: Janet) -> TerminalPalette {
    unsafe {
        let Some(t) = jtable::get_spec(spec, "terminal") else {
            conv::signal_err("theme/register: :terminal table required");
        };
        let ansi_v = jtable::get(t, "ansi");
        let is_array = janet_checktype(ansi_v, JanetType_JANET_ARRAY) != 0;
        let is_tuple = janet_checktype(ansi_v, JanetType_JANET_TUPLE) != 0;
        if (!is_array && !is_tuple) || janet_length(ansi_v) != 16 {
            conv::signal_err("theme/register: :terminal :ansi must hold 16 [r g b] slots");
        }
        let mut ansi = [(0, 0, 0); 16];
        for i in 0..16usize {
            let slot = if is_array {
                *(*janet_unwrap_array(ansi_v)).data.add(i)
            } else {
                *janet_unwrap_tuple(ansi_v).add(i)
            };
            ansi[i] = match parse_rgb(slot) {
                Some(c) => c,
                None => {
                    conv::signal_err("theme/register: every :ansi slot must be [r g b]");
                }
            };
        }
        TerminalPalette {
            fg: rgb(t, "fg"),
            bg: rgb(t, "bg"),
            cursor: rgb(t, "cursor"),
            ansi,
        }
    }
}

/// `(theme/register spec)` → `:ok`
///
/// Register a color theme from a spec table:
/// `{:name "ayu-mirage" :label "Ayu Mirage" :mode "dark" :aliases [...]
///   :chrome {...19 [r g b] keys} :syntax {...11} :terminal {...}}`.
/// Registering the same name from the same owner replaces the entry; a
/// name or alias claimed by another owner is an error.
unsafe extern "C-unwind" fn c_theme_register(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        if argc < 1 {
            conv::signal_err("theme/register: spec table required");
        }
        let spec = *argv.add(0);
        if !jtable::is_spec(spec) {
            conv::signal_err("theme/register: spec must be a table or struct");
        }
        let Some(name) = jtable::get_str(spec, "name") else {
            conv::signal_err("theme/register: :name is required");
        };
        let mode_str = jtable::get_str(spec, "mode").unwrap_or_default();
        let Some(mode) = ThemeMode::parse(&mode_str) else {
            conv::signal_err("theme/register: :mode must be \"dark\" or \"light\"");
        };
        let Some(chrome) = jtable::get_spec(spec, "chrome") else {
            conv::signal_err("theme/register: :chrome table required");
        };
        let owner = match current_context() {
            ExecContext::Extension(plugin) => Some(plugin),
            _ => None,
        };
        let theme = ThemeDef {
            label: jtable::get_str(spec, "label").unwrap_or_else(|| name.clone()),
            mode,
            aliases: jtable::get_str_array(spec, "aliases").unwrap_or_default(),
            palette: Palette {
                chrome: rgb(chrome, "chrome"),
                surface_panel: rgb(chrome, "surface-panel"),
                surface: rgb(chrome, "surface"),
                fill_muted: rgb(chrome, "fill-muted"),
                fill: rgb(chrome, "fill"),
                fill_strong: rgb(chrome, "fill-strong"),
                text_faint: rgb(chrome, "text-faint"),
                text_muted: rgb(chrome, "text-muted"),
                text_secondary: rgb(chrome, "text-secondary"),
                text_primary: rgb(chrome, "text-primary"),
                accent: rgb(chrome, "accent"),
                accent_muted: rgb(chrome, "accent-muted"),
                danger: rgb(chrome, "danger"),
                success: rgb(chrome, "success"),
                warning: rgb(chrome, "warning"),
                border: rgb(chrome, "border"),
                tab_active: rgb(chrome, "tab-active"),
                tab_hover: rgb(chrome, "tab-hover"),
                selection: rgb(chrome, "selection"),
                syntax: read_syntax(spec),
                terminal: read_terminal(spec),
            },
            owner,
            name,
        };
        match ed.themes.register(theme) {
            Ok(()) => conv::keyword("ok"),
            Err(e) => conv::signal_err(&e),
        }
    })
}

/// Theme metadata for scripts and tests.
unsafe fn theme_table(t: &ThemeDef) -> Janet {
    unsafe {
        let tbl = janet_wrap_table(janet_table(4));
        let t_tbl = janet_unwrap_table(tbl);
        janet_table_put(t_tbl, conv::keyword("name"), conv::string(&t.name));
        janet_table_put(t_tbl, conv::keyword("label"), conv::string(&t.label));
        janet_table_put(
            t_tbl,
            conv::keyword("mode"),
            conv::keyword(t.mode.as_str()),
        );
        let aliases = janet_array(t.aliases.len().max(1) as i32);
        for a in &t.aliases {
            janet_array_push(aliases, conv::string(a));
        }
        janet_table_put(
            t_tbl,
            conv::keyword("aliases"),
            janet_wrap_array(aliases),
        );
        tbl
    }
}

/// `(theme/list)` → array of `{:name :label :mode :aliases}` tables in
/// registration order
unsafe extern "C-unwind" fn c_theme_list(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let arr = janet_wrap_array(janet_array(ed.themes.count().max(1) as i32));
        for t in ed.themes.list() {
            janet_array_push(janet_unwrap_array(arr), theme_table(t));
        }
        arr
    })
}

/// `(theme/resolve name)` → `{:name :label :mode :aliases}` or nil
///
/// Exact id first, then a registered alias ("mocha" → "catppuccin-mocha").
unsafe extern "C-unwind" fn c_theme_resolve(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(name) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        match ed.themes.resolve(&name) {
            Some(t) => theme_table(t),
            None => conv::nil(),
        }
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"theme/register".as_ptr() as *const _,
            cfun: Some(c_theme_register as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Register a color theme from a spec table; see theme/define for the plugin-facing form".as_ptr() as *const _,
        },
        JanetReg {
            name: c"theme/list".as_ptr() as *const _,
            cfun: Some(c_theme_list as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return an array of {:name :label :mode :aliases} tables for every registered theme".as_ptr() as *const _,
        },
        JanetReg {
            name: c"theme/resolve".as_ptr() as *const _,
            cfun: Some(c_theme_resolve as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Resolve a theme name or alias to its {:name :label :mode :aliases} table, or nil"
                .as_ptr() as *const _,
        },
    ]
}
