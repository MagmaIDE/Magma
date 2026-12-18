//! Visual 3-Way Merge Conflict Editor & Interactive Rebase UI wiring.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use kernel::vcs::merge::MergeDocument;
use kernel::vcs::rebase::{RebaseAction, RebasePlan};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{AppState, AppWindow, MergeHunkRow, RebaseCommitRow, sync::refresh};

pub(crate) fn open(s: &mut AppState, tab: i32) {
    s.merge_rebase_visible = true;
    s.merge_rebase_tab = tab;
    s.merge_rebase_note.clear();
    s.editor.frame_dirty = true;
}

pub(crate) fn sync(app: &AppWindow, s: &AppState) {
    app.set_merge_rebase_visible(s.merge_rebase_visible);
    app.set_merge_rebase_tab(s.merge_rebase_tab);
    app.set_merge_rebase_note(s.merge_rebase_note.as_str().into());
    if !s.merge_rebase_visible {
        return;
    }
    let hunks = focused_hunks(s);
    app.set_merge_hunks(ModelRc::new(VecModel::from(hunks)));
    let rows: Vec<RebaseCommitRow> = s
        .rebase_plan
        .entries
        .iter()
        .enumerate()
        .map(|(idx, e)| RebaseCommitRow {
            index: idx as i32,
            action: e.action.as_str().into(),
            sha: e.sha.clone().into(),
            subject: e.subject.clone().into(),
        })
        .collect();
    app.set_rebase_rows(ModelRc::new(VecModel::from(rows)));
}

fn focused_hunks(s: &AppState) -> Vec<MergeHunkRow> {
    let Some(buf_key) = crate::projection::focused_key(&s.editor) else {
        return Vec::new();
    };
    let Some(arc) = s.editor.buffers.get(buf_key) else {
        return Vec::new();
    };
    let text = {
        let b = arc.lock().unwrap_or_else(|e| e.into_inner());
        b.slice(0, b.len())
    };
    MergeDocument::parse(&text)
        .hunks
        .into_iter()
        .map(|h| MergeHunkRow {
            index: h.index as i32,
            line_range: format!("L{}-L{}", h.start_line + 1, h.end_line + 1).into(),
            ours_label: h.ours_label.into(),
            theirs_label: h.theirs_label.into(),
            ours: h.ours.into(),
            has_base: h.base.is_some(),
            base: h.base.unwrap_or_default().into(),
            theirs: h.theirs.into(),
        })
        .collect()
}

fn next_action(a: RebaseAction) -> RebaseAction {
    match a {
        RebaseAction::Pick => RebaseAction::Reword,
        RebaseAction::Reword => RebaseAction::Edit,
        RebaseAction::Edit => RebaseAction::Squash,
        RebaseAction::Squash => RebaseAction::Fixup,
        RebaseAction::Fixup => RebaseAction::Drop,
        RebaseAction::Drop => RebaseAction::Pick,
    }
}

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_merge_resolve_hunk(move |hunk, choice| {
            let mut s = state.borrow_mut();
            let mut args = HashMap::new();
            args.insert("hunk".to_string(), ArgValue::Integer(hunk as i64));
            args.insert("choice".to_string(), ArgValue::String(choice.to_string()));
            match execute_command(&mut s.editor, "vc-merge-resolve", &args) {
                Ok(()) => s.merge_rebase_note = format!("Applied '{choice}'"),
                Err(e) => s.merge_rebase_note = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rebase_load(move |onto| {
            let mut s = state.borrow_mut();
            let Some(root) = s.editor.project_manager.project.root.clone() else {
                s.merge_rebase_note = "No project open".into();
                refresh(&weak, &mut s);
                return;
            };
            match RebasePlan::load_commits(&root, onto.as_str()) {
                Ok(plan) => {
                    s.merge_rebase_note = format!("Loaded {} commit(s)", plan.entries.len());
                    s.rebase_plan = plan;
                }
                Err(e) => s.merge_rebase_note = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rebase_cycle_action(move |idx| {
            let mut s = state.borrow_mut();
            if let Some(entry) = s.rebase_plan.entries.get_mut(idx.max(0) as usize) {
                entry.action = next_action(entry.action);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rebase_move(move |from, to| {
            let mut s = state.borrow_mut();
            if from >= 0 && to >= 0 {
                let _ = s.rebase_plan.move_entry(from as usize, to as usize);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rebase_apply(move |onto| {
            let mut s = state.borrow_mut();
            let Some(root) = s.editor.project_manager.project.root.clone() else {
                s.merge_rebase_note = "No project open".into();
                refresh(&weak, &mut s);
                return;
            };
            match s.rebase_plan.execute(&root, onto.as_str()) {
                Ok(msg) => {
                    s.merge_rebase_note = if msg.is_empty() {
                        "Interactive rebase completed".into()
                    } else {
                        msg
                    };
                }
                Err(e) => s.merge_rebase_note = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_merge_rebase_close(move || {
            let mut s = state.borrow_mut();
            s.merge_rebase_visible = false;
            refresh(&weak, &mut s);
        });
    }
}
