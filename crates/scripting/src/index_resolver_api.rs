//! Janet API for in-house WorkspaceIndex resolution, non-LSP references,
//! and structured CargoBuildModel queries.

use std::collections::HashMap;
use std::path::Path;

use evil_janet::*;
use kernel::index::{ResolutionConfidence, find_references, resolve_definition};
use kernel::project::{
    CargoBuildModel, CargoTargetKind, SearchScope, parse_cargo_json_diagnostic,
};

use super::conv;
use super::with_editor;

fn confidence_keyword(c: ResolutionConfidence) -> &'static str {
    match c {
        ResolutionConfidence::SameFile => "same-file",
        ResolutionConfidence::ImportedModule => "imported-module",
        ResolutionConfidence::WorkspaceStub => "workspace-stub",
    }
}

fn target_kind_keyword(k: &CargoTargetKind) -> &'static str {
    match k {
        CargoTargetKind::Lib => "lib",
        CargoTargetKind::Bin => "bin",
        CargoTargetKind::Test => "test",
        CargoTargetKind::Bench => "bench",
        CargoTargetKind::Example => "example",
    }
}

unsafe extern "C-unwind" fn c_index_index_file(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| {
        let Some(path) = (unsafe { conv::get_str(argc, argv, 0) }) else {
            return conv::nil();
        };
        let Some(text) = (unsafe { conv::get_str(argc, argv, 1) }) else {
            return conv::nil();
        };
        let (fid, _) = ed.project_manager.project.vfs.intern(&path);
        ed.workspace_index_mut().index_file(fid, &path, &text);
        conv::nil()
    })
}

unsafe extern "C-unwind" fn c_index_resolve_definition(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(from_path) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let Some(ident) = conv::get_str(argc, argv, 1) else {
            return janet_wrap_array(janet_array(0));
        };
        let Some(from_fid) = ed.project_manager.project.vfs.id_of(&from_path) else {
            return janet_wrap_array(janet_array(0));
        };
        let ws = ed.project_manager.project.workspace_model.snapshot();
        let defs = resolve_definition(
            ed.workspace_index(),
            &ed.project_manager.project.vfs,
            &ws,
            &SearchScope::ProjectFiles,
            from_fid,
            &ident,
        );
        let arr = janet_array(defs.len() as i32);
        for d in defs {
            let tbl = janet_table(5);
            janet_table_put(tbl, conv::keyword("path"), conv::string(&d.path));
            janet_table_put(tbl, conv::keyword("line"), conv::integer(d.line as i32));
            janet_table_put(tbl, conv::keyword("name"), conv::string(&d.name));
            janet_table_put(tbl, conv::keyword("kind"), conv::string(&d.kind));
            janet_table_put(
                tbl,
                conv::keyword("confidence"),
                conv::keyword(confidence_keyword(d.confidence)),
            );
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

unsafe extern "C-unwind" fn c_index_find_references(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(ident) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let ws = ed.project_manager.project.workspace_model.snapshot();
        let mut file_texts = HashMap::new();
        // Prefer open buffer contents, then fall back to on-disk candidate files.
        for (_, buf_arc) in ed.buffers.iter() {
            if let Ok(buf) = buf_arc.lock()
                && let Some(path) = &buf.path
                && let Some(fid) = ed.project_manager.project.vfs.id_of(path)
            {
                let len = buf.len();
                file_texts.insert(fid, buf.slice(0, len));
            }
        }
        if let Some(cands) = ed.workspace_index().candidate_files(&ident) {
            let root = ed.project_manager.project.root.clone();
            for fid in cands {
                if file_texts.contains_key(&fid) {
                    continue;
                }
                let Some(rel) = ed.project_manager.project.vfs.path_of(fid) else {
                    continue;
                };
                let full = match &root {
                    Some(r) if !Path::new(rel).is_absolute() => r.join(rel),
                    _ => Path::new(rel).to_path_buf(),
                };
                if let Ok(text) = std::fs::read_to_string(&full) {
                    file_texts.insert(fid, text);
                }
            }
        }
        let refs = find_references(
            ed.workspace_index(),
            &ed.project_manager.project.vfs,
            &ws,
            &SearchScope::ProjectFiles,
            &file_texts,
            &ident,
        );
        let arr = janet_array(refs.len() as i32);
        for r in refs {
            let tbl = janet_table(3);
            janet_table_put(tbl, conv::keyword("path"), conv::string(&r.path));
            janet_table_put(tbl, conv::keyword("line"), conv::integer(r.line as i32));
            janet_table_put(tbl, conv::keyword("column"), conv::integer(r.column as i32));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

unsafe extern "C-unwind" fn c_build_cargo_model(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(root) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(model) = CargoBuildModel::from_root(Path::new(&root)) else {
            return conv::nil();
        };
        let tbl = janet_table(3);
        janet_table_put(
            tbl,
            conv::keyword("workspace-root"),
            conv::string(&model.workspace_root.to_string_lossy()),
        );
        let members = janet_array(model.members.len() as i32);
        for m in &model.members {
            janet_array_push(members, conv::string(m));
        }
        janet_table_put(tbl, conv::keyword("members"), janet_wrap_array(members));
        let pkgs = janet_array(model.packages.len() as i32);
        for p in &model.packages {
            let pt = janet_table(4);
            janet_table_put(pt, conv::keyword("name"), conv::string(&p.name));
            janet_table_put(
                pt,
                conv::keyword("manifest-path"),
                conv::string(&p.manifest_path.to_string_lossy()),
            );
            let tarr = janet_array(p.targets.len() as i32);
            for t in &p.targets {
                let tt = janet_table(3);
                janet_table_put(tt, conv::keyword("name"), conv::string(&t.name));
                janet_table_put(
                    tt,
                    conv::keyword("kind"),
                    conv::keyword(target_kind_keyword(&t.kind)),
                );
                janet_table_put(
                    tt,
                    conv::keyword("src-path"),
                    conv::string(&t.src_path.to_string_lossy()),
                );
                janet_array_push(tarr, janet_wrap_table(tt));
            }
            janet_table_put(pt, conv::keyword("targets"), janet_wrap_array(tarr));
            let darr = janet_array(p.dependencies.len() as i32);
            for d in &p.dependencies {
                janet_array_push(darr, conv::string(d));
            }
            janet_table_put(pt, conv::keyword("dependencies"), janet_wrap_array(darr));
            janet_array_push(pkgs, janet_wrap_table(pt));
        }
        janet_table_put(tbl, conv::keyword("packages"), janet_wrap_array(pkgs));
        janet_wrap_table(tbl)
    }
}

unsafe extern "C-unwind" fn c_build_cargo_target_for_file(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(root) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(file) = conv::get_str(argc, argv, 1) else {
            return conv::nil();
        };
        let Some(model) = CargoBuildModel::from_root(Path::new(&root)) else {
            return conv::nil();
        };
        let Some((pkg, target)) = model.target_for_file(Path::new(&file)) else {
            return conv::nil();
        };
        let tbl = janet_table(4);
        janet_table_put(tbl, conv::keyword("package"), conv::string(&pkg.name));
        janet_table_put(tbl, conv::keyword("target"), conv::string(&target.name));
        janet_table_put(
            tbl,
            conv::keyword("kind"),
            conv::keyword(target_kind_keyword(&target.kind)),
        );
        janet_table_put(
            tbl,
            conv::keyword("src-path"),
            conv::string(&target.src_path.to_string_lossy()),
        );
        janet_wrap_table(tbl)
    }
}

unsafe extern "C-unwind" fn c_build_parse_cargo_json(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let diags: Vec<_> = text
            .lines()
            .filter_map(parse_cargo_json_diagnostic)
            .collect();
        let arr = janet_array(diags.len() as i32);
        for d in diags {
            let tbl = janet_table(6);
            janet_table_put(tbl, conv::keyword("file"), conv::string(&d.file));
            janet_table_put(tbl, conv::keyword("line"), conv::integer(d.line as i32));
            janet_table_put(tbl, conv::keyword("column"), conv::integer(d.column as i32));
            janet_table_put(tbl, conv::keyword("severity"), conv::string(&d.severity));
            janet_table_put(
                tbl,
                conv::keyword("code"),
                conv::string(d.code.as_deref().unwrap_or("")),
            );
            janet_table_put(tbl, conv::keyword("message"), conv::string(&d.message));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    }
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"index/index-file".as_ptr() as *const _,
            cfun: Some(c_index_index_file as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Index a file path and text into the active workspace index".as_ptr() as *const _,
        },
        JanetReg {
            name: c"index/resolve-definition".as_ptr() as *const _,
            cfun: Some(
                c_index_resolve_definition as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Resolve an identifier from a file path using imports and workspace stubs".as_ptr() as *const _,
        },
        JanetReg {
            name: c"index/find-references".as_ptr() as *const _,
            cfun: Some(
                c_index_find_references as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Find non-LSP identifier references across indexed workspace files".as_ptr() as *const _,
        },
        JanetReg {
            name: c"build/cargo-model".as_ptr() as *const _,
            cfun: Some(
                c_build_cargo_model as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Inspect a Cargo workspace root and return packages, members, and targets".as_ptr() as *const _,
        },
        JanetReg {
            name: c"build/cargo-target-for-file".as_ptr() as *const _,
            cfun: Some(
                c_build_cargo_target_for_file
                    as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Resolve the owning Cargo package and target for a source file path".as_ptr() as *const _,
        },
        JanetReg {
            name: c"build/parse-cargo-json".as_ptr() as *const _,
            cfun: Some(
                c_build_parse_cargo_json as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Parse cargo --message-format=json output into structured diagnostic tables".as_ptr() as *const _,
        },
    ]
}
