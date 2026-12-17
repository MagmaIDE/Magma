//! 3-way merge conflict resolution and interactive rebase commands.

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::state::{Editor, MessageKind};

use super::helpers::get_current_buffer_id;

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "vc-merge-open",
        "Inspect 3-way merge conflicts in the focused buffer and jump to the first conflict",
        vec![],
        |editor, _| {
            let buf_id = get_current_buffer_id(editor);
            let text = {
                let arc = editor.buffers.get(buf_id).ok_or("no active buffer")?;
                let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                buf.slice(0, buf.len())
            };
            let doc = vcs::merge::MergeDocument::parse(&text);
            if doc.hunks.is_empty() {
                editor.show_message(MessageKind::Info, "no merge conflicts in buffer");
                return Ok(());
            }
            let first_line = doc.hunks[0].start_line;
            if let Some(view) = editor.view_of_buffer_mut(buf_id) {
                let off = {
                    let buf = view.buffer.lock().unwrap_or_else(|e| e.into_inner());
                    buf.line_start_offset(first_line).unwrap_or(0)
                };
                view.set_cursor(off);
            }
            editor.show_message(
                MessageKind::Info,
                format!("{} merge conflict(s) found", doc.hunks.len()),
            );
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "vc-merge-resolve",
        "Resolve a merge conflict hunk (or all hunks when hunk = -1) with ours/theirs/both/base",
        vec![
            ArgSpec::new("choice", ArgType::String),
            ArgSpec::optional("hunk", ArgType::Integer, ArgValue::Integer(-1)),
        ],
        |editor, args| {
            let choice_str = args
                .get("choice")
                .and_then(|a| a.as_string())
                .ok_or("choice required (ours|theirs|both|base)")?;
            let choice = vcs::merge::MergeChoice::parse(choice_str)
                .ok_or_else(|| format!("unknown merge choice '{choice_str}'"))?;
            let hunk_idx = args.get("hunk").and_then(|a| a.as_integer()).unwrap_or(-1);
            let buf_id = get_current_buffer_id(editor);
            let (text, len) = {
                let arc = editor.buffers.get(buf_id).ok_or("no active buffer")?;
                let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                (buf.slice(0, buf.len()), buf.len())
            };
            let mut doc = vcs::merge::MergeDocument::parse(&text);
            if doc.hunks.is_empty() {
                return Err("no merge conflicts in buffer".to_string());
            }
            if hunk_idx < 0 {
                doc.resolve_all(choice);
            } else {
                doc.resolve_hunk(hunk_idx as usize, choice)?;
            }
            let rendered = doc.render();
            if let Some(view) = editor.view_of_buffer_mut(buf_id) {
                view.open_undo_session();
                view.replace(0, len, &rendered);
                view.close_undo_session();
            }
            editor.frame_dirty = true;
            editor.show_message(
                MessageKind::Info,
                format!("resolved; {} conflict(s) remaining", doc.unresolved_count()),
            );
            Ok(())
        },
    );

    cmds.register_fn(
        "vc-rebase-plan",
        "Open an interactive rebase todo buffer for commits since `onto`",
        vec![ArgSpec::new("onto", ArgType::String)],
        |editor, args| {
            let onto = args
                .get("onto")
                .and_then(|a| a.as_string())
                .ok_or("onto ref required")?;
            let root = editor
                .project_manager
                .project
                .root
                .clone()
                .ok_or("no project open")?;
            let plan = vcs::rebase::RebasePlan::load_commits(&root, onto)?;
            let header = format!(
                "# Interactive rebase onto {onto}\n# Actions: pick, reword, edit, squash, fixup, drop\n\n"
            );
            let content = format!("{header}{}", plan.to_todo_text());
            editor.create_buffer_from_str("*git-rebase-todo*", &content);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "vc-rebase-apply",
        "Execute the interactive rebase todo in the focused buffer onto `onto`",
        vec![ArgSpec::new("onto", ArgType::String)],
        |editor, args| {
            let onto = args
                .get("onto")
                .and_then(|a| a.as_string())
                .ok_or("onto ref required")?;
            let root = editor
                .project_manager
                .project
                .root
                .clone()
                .ok_or("no project open")?;
            let buf_id = get_current_buffer_id(editor);
            let text = {
                let arc = editor.buffers.get(buf_id).ok_or("no active buffer")?;
                let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                buf.slice(0, buf.len())
            };
            let plan = vcs::rebase::RebasePlan::parse_todo(&text);
            if plan.entries.is_empty() {
                return Err("rebase plan is empty".to_string());
            }
            let out = plan.execute(&root, onto)?;
            editor.show_message(
                MessageKind::Info,
                if out.is_empty() {
                    format!("rebased {} commit(s) onto {onto}", plan.entries.len())
                } else {
                    out
                },
            );
            Ok(())
        },
    );
}
