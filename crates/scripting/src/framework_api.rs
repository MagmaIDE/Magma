//! Janet API — framework detection, dynamic target discovery, and monorepo subprojects.

use std::path::PathBuf;

use evil_janet::*;
use kernel::project::framework::FrameworkRule;
use kernel::project::targets::{discover_subprojects, discover_targets};

use super::conv;
use super::jtable;
use super::with_editor;

fn resolve_root(ed: &kernel::state::Editor, opt_root: Option<String>) -> Option<PathBuf> {
    if let Some(r) = opt_root
        && !r.is_empty()
    {
        return Some(PathBuf::from(r));
    }
    ed.project_manager.project.root.clone()
}

/// `(project/detect-frameworks &opt root)` → array of tables `{:id :name :kind :source}`
unsafe extern "C-unwind" fn c_detect_frameworks(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let opt_root = conv::get_opt_str(argc, argv, 0).flatten();
        let Some(root) = resolve_root(ed, opt_root) else {
            return janet_wrap_array(janet_array(0));
        };
        let matches = ed.frameworks().detect(&root);
        let arr = janet_array(matches.len() as i32);
        for m in matches {
            let tbl = janet_table(4);
            janet_table_put(tbl, conv::keyword("id"), conv::string(&m.id));
            janet_table_put(tbl, conv::keyword("name"), conv::string(&m.name));
            janet_table_put(tbl, conv::keyword("kind"), conv::string(&m.kind));
            janet_table_put(tbl, conv::keyword("source"), conv::string(&m.source));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

/// `(project/discover-targets &opt root)` → array of tables `{:name :kind :command :args :cwd :source}`
unsafe extern "C-unwind" fn c_discover_targets(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let opt_root = conv::get_opt_str(argc, argv, 0).flatten();
        let Some(root) = resolve_root(ed, opt_root) else {
            return janet_wrap_array(janet_array(0));
        };
        let targets = discover_targets(&root);
        let arr = janet_array(targets.len() as i32);
        for t in targets {
            let tbl = janet_table(6);
            janet_table_put(tbl, conv::keyword("name"), conv::string(&t.name));
            janet_table_put(tbl, conv::keyword("kind"), conv::string(&t.kind));
            janet_table_put(tbl, conv::keyword("command"), conv::string(&t.command));
            let args = janet_array(t.args.len() as i32);
            for a in &t.args {
                janet_array_push(args, conv::string(a));
            }
            janet_table_put(tbl, conv::keyword("args"), janet_wrap_array(args));
            janet_table_put(
                tbl,
                conv::keyword("cwd"),
                t.cwd.as_deref().map(conv::string).unwrap_or_else(conv::nil),
            );
            janet_table_put(tbl, conv::keyword("source"), conv::string(&t.source));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

/// `(project/subprojects &opt root)` → array of tables `{:path :language :frameworks}`
unsafe extern "C-unwind" fn c_subprojects(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let opt_root = conv::get_opt_str(argc, argv, 0).flatten();
        let Some(root) = resolve_root(ed, opt_root) else {
            return janet_wrap_array(janet_array(0));
        };
        let subs = discover_subprojects(&root, ed.frameworks().rules());
        let arr = janet_array(subs.len() as i32);
        for s in subs {
            let tbl = janet_table(3);
            janet_table_put(tbl, conv::keyword("path"), conv::string(&s.path));
            janet_table_put(
                tbl,
                conv::keyword("language"),
                s.language
                    .as_deref()
                    .map(conv::string)
                    .unwrap_or_else(conv::nil),
            );
            let fws = janet_array(s.frameworks.len() as i32);
            for fw in &s.frameworks {
                janet_array_push(fws, conv::string(fw));
            }
            janet_table_put(tbl, conv::keyword("frameworks"), janet_wrap_array(fws));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

/// `(framework/register spec)` → `:ok`
///
/// Register a custom framework detection rule:
/// `{:id "remix" :name "Remix" :kind "web" :files ["remix.config.*"] :dep-file "package.json" :dep-keys ["@remix-run/node"]}`.
unsafe extern "C-unwind" fn c_framework_register(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        if argc < 1 || !jtable::is_spec(*argv) {
            conv::signal_err("framework/register: spec table or struct required");
        }
        let spec = *argv;
        let id = jtable::get_str(spec, "id").unwrap_or_default();
        let name = jtable::get_str(spec, "name").unwrap_or_else(|| id.clone());
        let kind = jtable::get_str(spec, "kind").unwrap_or_else(|| "web".to_string());
        let files = jtable::get_str_array(spec, "files").unwrap_or_default();
        let dep_file = jtable::get_str(spec, "dep-file");
        let dep_keys = jtable::get_str_array(spec, "dep-keys").unwrap_or_default();
        let rule = FrameworkRule {
            id,
            name,
            kind,
            files,
            dep_file,
            dep_keys,
        };
        if let Err(e) = ed.frameworks_mut().register(rule) {
            conv::signal_err(&format!("framework/register: {e}"));
        }
        conv::keyword("ok")
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"project/detect-frameworks".as_ptr(),
            cfun: Some(c_detect_frameworks),
            documentation: c"(project/detect-frameworks &opt root)\nDetect frameworks in root or the active project.".as_ptr(),
        },
        JanetReg {
            name: c"project/discover-targets".as_ptr(),
            cfun: Some(c_discover_targets),
            documentation: c"(project/discover-targets &opt root)\nDiscover runnable scripts and targets in root or the active project.".as_ptr(),
        },
        JanetReg {
            name: c"project/subprojects".as_ptr(),
            cfun: Some(c_subprojects),
            documentation: c"(project/subprojects &opt root)\nDiscover monorepo workspace sub-projects.".as_ptr(),
        },
        JanetReg {
            name: c"framework/register".as_ptr(),
            cfun: Some(c_framework_register),
            documentation: c"(framework/register spec)\nRegister a content-aware framework detection rule.".as_ptr(),
        },
    ]
}
