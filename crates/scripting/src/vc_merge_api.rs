//! Janet API — 3-way merge conflict resolution and interactive rebase planning.

use evil_janet::*;

use super::conv;
use super::{with_editor, with_editor_try};

/// `(vc/merge-conflicts buf-id)` → array of `{:index :start-line :end-line :ours :theirs :base}`
unsafe extern "C-unwind" fn c_vc_merge_conflicts(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let Some(arc) = ed.buffers.get(buf_id as usize) else {
            return janet_wrap_array(janet_array(0));
        };
        let text = {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            buf.slice(0, buf.len())
        };
        let doc = kernel::vcs::merge::MergeDocument::parse(&text);
        let arr = janet_array(doc.hunks.len() as i32);
        for h in doc.hunks {
            let tbl = janet_table(6);
            janet_table_put(tbl, conv::keyword("index"), conv::integer(h.index as i32));
            janet_table_put(
                tbl,
                conv::keyword("start-line"),
                conv::integer(h.start_line as i32),
            );
            janet_table_put(
                tbl,
                conv::keyword("end-line"),
                conv::integer(h.end_line as i32),
            );
            janet_table_put(tbl, conv::keyword("ours"), conv::string(&h.ours));
            janet_table_put(tbl, conv::keyword("theirs"), conv::string(&h.theirs));
            janet_table_put(
                tbl,
                conv::keyword("base"),
                match &h.base {
                    Some(b) => conv::string(b),
                    None => conv::nil(),
                },
            );
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

/// `(vc/merge-resolve buf-id hunk choice)` → remaining conflict count
unsafe extern "C-unwind" fn c_vc_merge_resolve(argc: i32, argv: *mut Janet) -> Janet {
    with_editor_try(|ed| unsafe {
        let buf_id = conv::get_int(argc, argv, 0)
            .ok_or_else(|| "vc/merge-resolve: buf-id required".to_string())?
            as usize;
        let hunk = conv::get_int(argc, argv, 1)
            .ok_or_else(|| "vc/merge-resolve: hunk index required (-1 for all)".to_string())?;
        let choice_str = conv::get_str(argc, argv, 2)
            .ok_or_else(|| "vc/merge-resolve: choice required".to_string())?;
        let choice = kernel::vcs::merge::MergeChoice::parse(&choice_str)
            .ok_or_else(|| format!("vc/merge-resolve: unknown choice '{choice_str}'"))?;
        let (text, len) = {
            let arc = ed
                .buffers
                .get(buf_id)
                .ok_or_else(|| "vc/merge-resolve: unknown buffer".to_string())?;
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            (buf.slice(0, buf.len()), buf.len())
        };
        let mut doc = kernel::vcs::merge::MergeDocument::parse(&text);
        if hunk < 0 {
            doc.resolve_all(choice);
        } else {
            doc.resolve_hunk(hunk as usize, choice)?;
        }
        let rendered = doc.render();
        if let Some(view) = ed.view_of_buffer_mut(buf_id) {
            view.open_undo_session();
            view.replace(0, len, &rendered);
            view.close_undo_session();
        }
        ed.frame_dirty = true;
        Ok(conv::integer(doc.unresolved_count() as i32))
    })
}

/// `(vc/rebase-parse todo-text)` → array of `{:action :sha :subject}`
unsafe extern "C-unwind" fn c_vc_rebase_parse(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let plan = kernel::vcs::rebase::RebasePlan::parse_todo(&text);
        let arr = janet_array(plan.entries.len() as i32);
        for e in plan.entries {
            let tbl = janet_table(3);
            janet_table_put(
                tbl,
                conv::keyword("action"),
                conv::string(e.action.as_str()),
            );
            janet_table_put(tbl, conv::keyword("sha"), conv::string(&e.sha));
            janet_table_put(tbl, conv::keyword("subject"), conv::string(&e.subject));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    }
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"vc/merge-conflicts".as_ptr(),
            cfun: Some(c_vc_merge_conflicts),
            documentation: c"(vc/merge-conflicts buf-id)\nList 3-way merge conflict hunks in a buffer.".as_ptr(),
        },
        JanetReg {
            name: c"vc/merge-resolve".as_ptr(),
            cfun: Some(c_vc_merge_resolve),
            documentation: c"(vc/merge-resolve buf-id hunk choice)\nResolve a merge conflict hunk (or -1 for all) using ours/theirs/both/base.".as_ptr(),
        },
        JanetReg {
            name: c"vc/rebase-parse".as_ptr(),
            cfun: Some(c_vc_rebase_parse),
            documentation: c"(vc/rebase-parse todo-text)\nParse an interactive git-rebase-todo script into entries.".as_ptr(),
        },
    ]
}
