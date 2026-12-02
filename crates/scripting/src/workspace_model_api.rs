//! Janet API for the entity-based Workspace Model and Analysis Daemon.

use std::path::Path;

use evil_janet::*;
use kernel::project::{ModuleEntity, RootKind};
use kernel::semantic::analysis_service::AnalysisService;

use super::conv;
use super::with_editor;

unsafe fn module_to_janet(m: &ModuleEntity) -> Janet {
    unsafe {
        let tbl = janet_table(5);
        janet_table_put(tbl, conv::keyword("id"), conv::integer(m.id.0 as i32));
        janet_table_put(tbl, conv::keyword("name"), conv::string(&m.name));
        janet_table_put(
            tbl,
            conv::keyword("root"),
            conv::string(&m.root.to_string_lossy()),
        );
        janet_table_put(tbl, conv::keyword("language"), conv::string(&m.language));
        let facets = janet_array(m.facets.len() as i32);
        for f in &m.facets {
            janet_array_push(facets, conv::string(&f.id));
        }
        janet_table_put(tbl, conv::keyword("facets"), janet_wrap_array(facets));
        janet_wrap_table(tbl)
    }
}

fn root_kind_keyword(kind: RootKind) -> &'static str {
    match kind {
        RootKind::Source => "source",
        RootKind::Test => "test",
        RootKind::Resource => "resource",
        RootKind::Generated => "generated",
        RootKind::Excluded => "excluded",
    }
}

unsafe extern "C-unwind" fn c_project_modules(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let snap = ed.project_manager.project.workspace_model.snapshot();
        let arr = janet_array(snap.modules.len() as i32);
        for m in &snap.modules {
            janet_array_push(arr, module_to_janet(m));
        }
        janet_wrap_array(arr)
    })
}

unsafe extern "C-unwind" fn c_project_module_for_path(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(path) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let snap = ed.project_manager.project.workspace_model.snapshot();
        match snap.module_for_path(Path::new(&path)) {
            Some(m) => module_to_janet(m),
            None => conv::nil(),
        }
    })
}

unsafe extern "C-unwind" fn c_project_root_kind(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(path) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let snap = ed.project_manager.project.workspace_model.snapshot();
        match snap.root_kind_for_path(Path::new(&path)) {
            Some(kind) => conv::keyword(root_kind_keyword(kind)),
            None => conv::nil(),
        }
    })
}

unsafe extern "C-unwind" fn c_semantic_dumb_mode(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| conv::boolean(AnalysisService::is_dumb_mode(ed)))
}

unsafe extern "C-unwind" fn c_semantic_set_dumb_mode(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let dumb = conv::get_bool(argc, argv, 0).unwrap_or(false);
        let reason = conv::get_str(argc, argv, 1).unwrap_or_else(|| "indexing".to_string());
        AnalysisService::set_dumb_mode(ed, dumb, &reason);
        conv::nil()
    })
}

unsafe extern "C-unwind" fn c_semantic_route_lsp(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(path) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let lang = conv::get_str(argc, argv, 1).unwrap_or_default();
        let route = AnalysisService::route_lsp(ed, &path, &lang);
        let tbl = janet_table(4);
        janet_table_put(tbl, conv::keyword("module"), conv::string(&route.module_name));
        janet_table_put(
            tbl,
            conv::keyword("root"),
            conv::string(&route.module_root.to_string_lossy()),
        );
        janet_table_put(
            tbl,
            conv::keyword("language"),
            conv::string(&route.language_id),
        );
        janet_table_put(
            tbl,
            conv::keyword("server-key"),
            conv::string(&route.server_key),
        );
        janet_wrap_table(tbl)
    })
}

unsafe extern "C-unwind" fn c_semantic_run_inspections(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let buf_id = conv::get_int(argc, argv, 0).unwrap_or(-1) as usize;
        let diags = AnalysisService::run_inspections_for_buffer(ed, buf_id);
        let arr = janet_array(diags.len() as i32);
        for d in &diags {
            let entry = janet_array(4);
            janet_array_push(entry, conv::integer(d.line as i32));
            janet_array_push(entry, conv::integer(d.column as i32));
            janet_array_push(entry, conv::string(d.severity.as_str()));
            janet_array_push(entry, conv::string(&d.message));
            janet_array_push(arr, janet_wrap_array(entry));
        }
        janet_wrap_array(arr)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"project/modules".as_ptr() as *const _,
            cfun: Some(c_project_modules as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return modules discovered in the active workspace model".as_ptr() as *const _,
        },
        JanetReg {
            name: c"project/module-for-path".as_ptr() as *const _,
            cfun: Some(
                c_project_module_for_path as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Return the owning workspace module table for a file path, or nil".as_ptr() as *const _,
        },
        JanetReg {
            name: c"project/root-kind".as_ptr() as *const _,
            cfun: Some(
                c_project_root_kind as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Return the content root kind keyword (:source :test :resource :generated :excluded) for a path".as_ptr() as *const _,
        },
        JanetReg {
            name: c"semantic/dumb-mode?".as_ptr() as *const _,
            cfun: Some(
                c_semantic_dumb_mode as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Return true while the analysis daemon is in dumb (indexing) mode".as_ptr() as *const _,
        },
        JanetReg {
            name: c"semantic/set-dumb-mode".as_ptr() as *const _,
            cfun: Some(
                c_semantic_set_dumb_mode as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Enable or disable analysis daemon dumb mode with an optional reason".as_ptr() as *const _,
        },
        JanetReg {
            name: c"semantic/route-lsp".as_ptr() as *const _,
            cfun: Some(
                c_semantic_route_lsp as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Resolve the module-scoped LSP server route for a file path and language".as_ptr() as *const _,
        },
        JanetReg {
            name: c"semantic/run-inspections".as_ptr() as *const _,
            cfun: Some(
                c_semantic_run_inspections as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Run local inspections for a buffer and return diagnostics".as_ptr() as *const _,
        },
    ]
}
