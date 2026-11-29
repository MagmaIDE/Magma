//! Janet API for plugin-contributed semantic intelligence:
//!   (semantic/publish-symbols path lang symbols)
//!   (semantic/publish-references path refs)
//!   (semantic/publish-dependencies path deps)
//!   (semantic/publish-diagnostics server path diagnostics)
//!
//! Lets third-party language plugins (and analyzers like jlsp) populate the
//! editor's unified `SymbolIndex`, `ProjectGraph`, and merged diagnostics store
//! without patching Rust.

use super::conv;
use super::with_editor;
use evil_janet::*;
use kernel::extension::Capability;
use kernel::semantic::{Diagnostic, DiagnosticSeverity, Symbol, SymbolKind};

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

fn parse_symbol_kind(s: &str) -> SymbolKind {
    match s {
        "function" => SymbolKind::Function,
        "method" => SymbolKind::Method,
        "struct" => SymbolKind::Struct,
        "enum" => SymbolKind::Enum,
        "class" => SymbolKind::Class,
        "module" => SymbolKind::Module,
        "constant" => SymbolKind::Constant,
        "variable" => SymbolKind::Variable,
        "interface" => SymbolKind::Interface,
        _ => SymbolKind::Unknown,
    }
}

fn parse_severity(s: &str) -> DiagnosticSeverity {
    match s {
        "error" | "E" => DiagnosticSeverity::Error,
        "warning" | "warn" | "W" => DiagnosticSeverity::Warning,
        "info" | "information" | "I" => DiagnosticSeverity::Info,
        _ => DiagnosticSeverity::Hint,
    }
}

/// `(semantic/publish-symbols path lang symbols)` → count
/// Each entry in `symbols` is `[name kind line col &opt doc]`.
unsafe extern "C-unwind" fn c_semantic_publish_symbols(argc: i32, argv: *mut Janet) -> Janet {
    if !super::extension_api::check_capability(&Capability::EditorAccess) {
        conv::signal_err("semantic/publish-symbols requires the EditorAccess capability");
    }
    with_editor(|ed| unsafe {
        let Some(path) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("semantic/publish-symbols requires path")
        };
        let lang = conv::get_str(argc, argv, 1).unwrap_or_default();
        let raw_list = if argc >= 3 {
            janet_seq_items(*argv.add(2))
        } else {
            Vec::new()
        };
        let mut symbols = Vec::with_capacity(raw_list.len());
        let mut sym_names = Vec::with_capacity(raw_list.len());
        for entry in raw_list {
            let fields = janet_seq_items(entry);
            let Some(name) = fields.first().and_then(|&v| janet_to_str(v)) else {
                continue;
            };
            let kind = fields
                .get(1)
                .and_then(|&v| janet_to_str(v))
                .map(|s| parse_symbol_kind(&s))
                .unwrap_or(SymbolKind::Unknown);
            let line = fields.get(2).and_then(|&v| janet_to_usize(v)).unwrap_or(0);
            let column = fields.get(3).and_then(|&v| janet_to_usize(v)).unwrap_or(0);
            let documentation = fields.get(4).and_then(|&v| janet_to_str(v));
            sym_names.push(name.clone());
            symbols.push(Symbol {
                name,
                kind,
                file: path.clone(),
                line,
                column,
                documentation,
            });
        }
        let count = symbols.len();
        ed.semantic.symbol_index.add_symbols(&path, symbols);
        ed.semantic.project_graph.add_file(&path, &lang, sym_names);
        conv::integer(count as i32)
    })
}

/// `(semantic/publish-references path refs)` → count
/// Each entry in `refs` is `[name line col]`.
unsafe extern "C-unwind" fn c_semantic_publish_references(argc: i32, argv: *mut Janet) -> Janet {
    if !super::extension_api::check_capability(&Capability::EditorAccess) {
        conv::signal_err("semantic/publish-references requires the EditorAccess capability");
    }
    with_editor(|ed| unsafe {
        let Some(path) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("semantic/publish-references requires path")
        };
        let raw_list = if argc >= 2 {
            janet_seq_items(*argv.add(1))
        } else {
            Vec::new()
        };
        let mut count = 0usize;
        for entry in raw_list {
            let fields = janet_seq_items(entry);
            let Some(name) = fields.first().and_then(|&v| janet_to_str(v)) else {
                continue;
            };
            let line = fields.get(1).and_then(|&v| janet_to_usize(v)).unwrap_or(0);
            let column = fields.get(2).and_then(|&v| janet_to_usize(v)).unwrap_or(0);
            ed.semantic
                .symbol_index
                .add_reference(&name, &path, line, column);
            count += 1;
        }
        conv::integer(count as i32)
    })
}

/// `(semantic/publish-dependencies path deps)` → count
/// `deps` is a sequence of dependency file path strings.
unsafe extern "C-unwind" fn c_semantic_publish_dependencies(argc: i32, argv: *mut Janet) -> Janet {
    if !super::extension_api::check_capability(&Capability::EditorAccess) {
        conv::signal_err("semantic/publish-dependencies requires the EditorAccess capability");
    }
    with_editor(|ed| unsafe {
        let Some(path) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("semantic/publish-dependencies requires path")
        };
        let raw_list = if argc >= 2 {
            janet_seq_items(*argv.add(1))
        } else {
            Vec::new()
        };
        let mut count = 0usize;
        for item in raw_list {
            if let Some(dep) = janet_to_str(item) {
                ed.semantic.project_graph.add_dependency(&path, &dep);
                count += 1;
            }
        }
        conv::integer(count as i32)
    })
}

/// `(semantic/publish-diagnostics server path diagnostics)` → count
/// Each entry in `diagnostics` is `[line col severity message &opt end-line end-col]`.
unsafe extern "C-unwind" fn c_semantic_publish_diagnostics(argc: i32, argv: *mut Janet) -> Janet {
    if !super::extension_api::check_capability(&Capability::EditorAccess) {
        conv::signal_err("semantic/publish-diagnostics requires the EditorAccess capability");
    }
    with_editor(|ed| unsafe {
        let Some(server) = conv::get_str(argc, argv, 0) else {
            conv::signal_err("semantic/publish-diagnostics requires server id")
        };
        let Some(path) = conv::get_str(argc, argv, 1) else {
            conv::signal_err("semantic/publish-diagnostics requires path")
        };
        let raw_list = if argc >= 3 {
            janet_seq_items(*argv.add(2))
        } else {
            Vec::new()
        };
        let mut diags = Vec::with_capacity(raw_list.len());
        for entry in raw_list {
            let fields = janet_seq_items(entry);
            let line = fields.first().and_then(|&v| janet_to_usize(v)).unwrap_or(0);
            let column = fields.get(1).and_then(|&v| janet_to_usize(v)).unwrap_or(0);
            let severity = fields
                .get(2)
                .and_then(|&v| janet_to_str(v))
                .map(|s| parse_severity(&s))
                .unwrap_or(DiagnosticSeverity::Warning);
            let Some(message) = fields.get(3).and_then(|&v| janet_to_str(v)) else {
                continue;
            };
            let end_line = fields
                .get(4)
                .and_then(|&v| janet_to_usize(v))
                .unwrap_or(line);
            let end_column = fields
                .get(5)
                .and_then(|&v| janet_to_usize(v))
                .unwrap_or(column);
            diags.push(Diagnostic {
                message,
                severity,
                line,
                column,
                end_line,
                end_column,
            });
        }
        let merged = ed
            .semantic
            .update_diagnostics_for_server(&path, &server, diags);
        for (_, arc) in ed.buffers.iter_mut() {
            let mut buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            if buf.path.as_deref() == Some(path.as_str()) {
                buf.set_lsp_diagnostics(merged.clone());
                break;
            }
        }
        ed.quickfix_epoch += 1;
        ed.frame_dirty = true;
        conv::integer(merged.len() as i32)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"semantic/publish-symbols".as_ptr() as *const _,
            cfun: Some(
                c_semantic_publish_symbols as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Publish plugin-extracted symbols for a file into the semantic index"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"semantic/publish-references".as_ptr() as *const _,
            cfun: Some(
                c_semantic_publish_references
                    as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Publish plugin-resolved symbol references for a file".as_ptr()
                as *const _,
        },
        JanetReg {
            name: c"semantic/publish-dependencies".as_ptr() as *const _,
            cfun: Some(
                c_semantic_publish_dependencies
                    as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Publish file dependency edges into the semantic project graph"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"semantic/publish-diagnostics".as_ptr() as *const _,
            cfun: Some(
                c_semantic_publish_diagnostics
                    as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Publish provenance-tagged diagnostics from a plugin analyzer"
                .as_ptr() as *const _,
        },
    ]
}
