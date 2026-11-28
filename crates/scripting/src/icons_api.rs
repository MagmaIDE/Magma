//! Janet API for icon packs — install glyph packs, per-extension
//! overrides, and VS Code icon-theme loading.

use super::conv;
use super::with_editor;
use evil_janet::*;
use kernel::icons::{IconKind, IconPack};
use std::collections::HashMap;

/// Extract one icon spec from a Janet value:
///   - codepoint integer, or `[codepoint [r g b]]` → font glyph
///   - `"tech/rust"` → bundled asset, tinted with its default color key
///   - `["tech/rust" "icon-rust"]` → bundled asset + explicit color key
unsafe fn icon_from_val(v: Janet) -> Option<IconKind> {
    unsafe {
        if janet_checktype(v, JanetType_JANET_NUMBER) != 0 {
            let cp = janet_unwrap_number(v) as u32;
            char::from_u32(cp).map(IconKind::glyph)
        } else if janet_checktype(v, JanetType_JANET_STRING) != 0
            || janet_checktype(v, JanetType_JANET_KEYWORD) != 0
        {
            string_of(v).map(|s| IconKind::asset(&s))
        } else if janet_checktype(v, JanetType_JANET_TUPLE) != 0
            || janet_checktype(v, JanetType_JANET_ARRAY) != 0
        {
            let first = janet_in(v, conv::integer(0));
            let second = janet_in(v, conv::integer(1));
            if janet_checktype(first, JanetType_JANET_NUMBER) != 0 {
                let glyph = char::from_u32(janet_unwrap_number(first) as u32)?;
                let color = if janet_checktype(second, JanetType_JANET_TUPLE) != 0
                    || janet_checktype(second, JanetType_JANET_ARRAY) != 0
                {
                    let mut c = [0u8; 3];
                    for (i, slot) in c.iter_mut().enumerate() {
                        let part = janet_in(second, conv::integer(i as i32));
                        if janet_checktype(part, JanetType_JANET_NUMBER) != 0 {
                            *slot = janet_unwrap_number(part).clamp(0.0, 255.0) as u8;
                        }
                    }
                    Some((c[0], c[1], c[2]))
                } else {
                    None
                };
                Some(IconKind::Glyph { glyph, color })
            } else if let Some(name) = string_of(first) {
                let color = string_of(second);
                Some(IconKind::Asset { name, color })
            } else {
                None
            }
        } else {
            None
        }
    }
}

/// Copy a Janet table of `{key icon-spec}` into a Rust map.  Keys may be
/// strings or keywords; extension keys lose leading dots.
unsafe fn string_of(v: Janet) -> Option<String> {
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

unsafe fn copy_map(ds: Janet, out: &mut HashMap<String, IconKind>, strip_dots: bool) {
    unsafe {
        if janet_checktype(ds, JanetType_JANET_TABLE) == 0 {
            return;
        }
        let tbl = &*janet_unwrap_table(ds);
        for i in 0..tbl.capacity {
            let kv = &*tbl.data.add(i as usize);
            if janet_checktype(kv.key, JanetType_JANET_NIL) != 0 {
                continue;
            }
            let Some(key) = string_of(kv.key) else {
                continue;
            };
            let Some(icon) = icon_from_val(kv.value) else {
                continue;
            };
            let key = if strip_dots {
                key.trim_start_matches('.').to_lowercase()
            } else {
                key
            };
            out.insert(key, icon);
        }
    }
}

unsafe fn single_icon(ds: Janet, key: &str) -> Option<IconKind> {
    unsafe {
        let v = janet_in(ds, conv::keyword(key));
        if janet_checktype(v, JanetType_JANET_NIL) != 0 {
            None
        } else {
            icon_from_val(v)
        }
    }
}

/// (icons/set-pack name spec) → nil
///
/// `spec` is a table: `{:files {".rs" icon …} :file-names {"Makefile" icon …}
/// :dir-names {"src" icon …} :default-file icon :folder icon :folder-open icon}`
/// where an icon is a codepoint, `[codepoint [r g b]]`, an asset name, or
/// `[asset-name color-key]`.  The pack named "default" is snapshotted so the
/// `icon-pack` option can restore it.
unsafe extern "C-unwind" fn c_set_pack(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(name) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("icons/set-pack requires a pack name")
        };
        if argc < 2 || janet_checktype(*argv.add(1), JanetType_JANET_TABLE) == 0 {
            conv::signal_err("icons/set-pack requires a spec table")
        }
        let spec = *argv.add(1);
        let mut pack = IconPack::empty(&name);
        copy_map(
            janet_in(spec, conv::keyword("files")),
            &mut pack.extensions,
            true,
        );
        copy_map(
            janet_in(spec, conv::keyword("file-names")),
            &mut pack.file_names,
            false,
        );
        copy_map(
            janet_in(spec, conv::keyword("dir-names")),
            &mut pack.dir_names,
            false,
        );
        pack.default_file = single_icon(spec, "default-file");
        pack.folder = single_icon(spec, "folder");
        pack.folder_open = single_icon(spec, "folder-open");
        if let Some(missing) = first_missing_asset(&pack) {
            conv::signal_err(&format!(
                "icons/set-pack: unknown asset {missing:?} (see icons/asset-exists)"
            ));
        }
        if name == "default" {
            ed.default_icons = pack.clone();
        }
        ed.icons = pack;
        conv::nil()
    })
}

/// (icons/lookup filename) → string or nil
unsafe extern "C-unwind" fn c_lookup(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(name) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("icons/lookup requires a file name")
        };
        match ed.icons.lookup(&name) {
            Some(IconKind::Glyph { glyph, .. }) => conv::string(&glyph.to_string()),
            Some(IconKind::Asset { name, .. }) => conv::string(name),
            _ => conv::nil(),
        }
    })
}

/// (icons/current) → string
unsafe extern "C-unwind" fn c_current(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| conv::string(&ed.icons.name))
}

/// (icons/load-pack name-or-path) → name
///
/// Loads a VS Code icon-theme pack (a manifest file or a directory holding
/// one) and records it in the `icon-pack` option so it persists.
unsafe extern "C-unwind" fn c_load_pack(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(target) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("icons/load-pack requires a pack name or path")
        };
        match kernel::icons::find_and_load(std::path::Path::new(&target)) {
            Ok(pack) => {
                let name = pack.name.clone();
                ed.icons = pack;
                ed.options.insert("icon-pack".to_string(), name.clone());
                conv::string(&name)
            }
            Err(e) => conv::signal_err(&format!("icons/load-pack: {e}")),
        }
    })
}

/// (icons/asset-exists name) → boolean
unsafe extern "C-unwind" fn c_asset_exists(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(name) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("icons/asset-exists requires an asset name")
        };
        conv::boolean(kernel::icons::assets::lookup(&name).is_some())
    }
}

/// First asset name in a pack that the bundled registry does not know —
/// a typo must fail at pack install, not render as an empty icon later.
fn first_missing_asset(pack: &IconPack) -> Option<String> {
    let check = |kind: &IconKind| match kind {
        IconKind::Asset { name, .. }
            if kernel::icons::assets::lookup(name).is_none() =>
        {
            Some(name.clone())
        }
        _ => None,
    };
    pack.extensions
        .values()
        .chain(pack.file_names.values())
        .chain(pack.dir_names.values())
        .chain(pack.default_file.iter())
        .chain(pack.folder.iter())
        .chain(pack.folder_open.iter())
        .find_map(check)
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"icons/asset-exists".as_ptr() as *const _,
            cfun: Some(c_asset_exists),
            documentation: c"(icons/asset-exists name) → boolean — whether a name (like \"tech/rust\") exists in the bundled asset registry".as_ptr() as *const _,
        },
        JanetReg {
            name: c"icons/set-pack".as_ptr() as *const _,
            cfun: Some(c_set_pack),
            documentation: c"(icons/set-pack name spec) → nil — install an icon pack from a spec table {:files {:ext icon} :file-names {:name icon} :dir-names {:dir icon} :default-file icon :folder icon :folder-open icon}; an icon is a codepoint, [codepoint [r g b]], an asset name like \"tech/rust\", or [asset-name color-key]".as_ptr() as *const _,
        },
        JanetReg {
            name: c"icons/lookup".as_ptr() as *const _,
            cfun: Some(c_lookup),
            documentation: c"(icons/lookup filename) → string or nil — the active pack's glyph or asset name for a file name".as_ptr() as *const _,
        },
        JanetReg {
            name: c"icons/current".as_ptr() as *const _,
            cfun: Some(c_current),
            documentation: c"(icons/current) → string — the name of the active icon pack".as_ptr() as *const _,
        },
        JanetReg {
            name: c"icons/load-pack".as_ptr() as *const _,
            cfun: Some(c_load_pack),
            documentation: c"(icons/load-pack name-or-path) → name — load a VS Code icon-theme pack by path or name in an icon-pack search dir".as_ptr() as *const _,
        },
    ]
}
