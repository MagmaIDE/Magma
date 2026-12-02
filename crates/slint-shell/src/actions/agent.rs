//! Agent tool-window wiring: sessions, transcript expansion, code actions,
//! approvals, diff/revert, and plan execution.

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::{AppState, AppWindow, projection, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    super::agent_composer::install(app, Rc::clone(&state));

    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_toggle(move || {
            let mut s = state.borrow_mut();
            s.agent_open = !s.agent_open;
            if s.agent_open {
                s.db_open = false;
                s.build_open = false;
                s.containers_open = false;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_submit(move || {
            let prompt = weak
                .upgrade()
                .map(|a| a.get_agent_prompt().to_string())
                .unwrap_or_default();
            if prompt.trim().is_empty() {
                return;
            }
            if let Some(app) = weak.upgrade() {
                app.set_agent_prompt("".into());
            }
            let mut s = state.borrow_mut();

            // Intercept leading slash commands (/compact, /clear, /rewind, /fork, /worktree, custom).
            let root = s.editor.project_manager.project.root.as_deref();
            let mut prompt_text = prompt;
            if let Some(action) = kernel::agent::rules::parse_slash_command(&prompt_text, root) {
                match action {
                    kernel::agent::rules::SlashAction::Compact => {
                        if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                            match kernel::agent::session_ops::compact_session(&mut s.editor, id) {
                                Ok(msg) => s.message = msg,
                                Err(e) => s.message = e,
                            }
                        }
                        refresh(&weak, &mut s);
                        return;
                    }
                    kernel::agent::rules::SlashAction::Clear => {
                        s.agent_active = Some(0);
                        s.message = "started new conversation".into();
                        refresh(&weak, &mut s);
                        return;
                    }
                    kernel::agent::rules::SlashAction::Rewind(turn) => {
                        if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                            match kernel::agent::session_ops::rewind_to_turn(
                                &mut s.editor,
                                id,
                                turn,
                            ) {
                                Ok(msg) => {
                                    s.editor.frame_dirty = true;
                                    s.message = msg;
                                }
                                Err(e) => s.message = e,
                            }
                        }
                        refresh(&weak, &mut s);
                        return;
                    }
                    kernel::agent::rules::SlashAction::Fork(turn) => {
                        if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                            match kernel::agent::session_ops::fork_session_at_turn(
                                &mut s.editor,
                                id,
                                turn,
                            ) {
                                Ok(new_id) => {
                                    s.agent_active = Some(new_id);
                                    s.message = format!("forked into session {new_id}");
                                }
                                Err(e) => s.message = e,
                            }
                        }
                        refresh(&weak, &mut s);
                        return;
                    }
                    kernel::agent::rules::SlashAction::Worktree(branch) => {
                        if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                            match kernel::agent::worktree::create_session_worktree(
                                &mut s.editor,
                                id,
                                &branch,
                            ) {
                                Ok(wt) => s.message = format!("session isolated in worktree {wt}"),
                                Err(e) => s.message = e,
                            }
                        }
                        refresh(&weak, &mut s);
                        return;
                    }
                    kernel::agent::rules::SlashAction::Prompt(expanded) => {
                        prompt_text = expanded;
                    }
                }
            }

            let mut composed = String::new();
            for att in std::mem::take(&mut s.agent_attachments) {
                composed.push_str(&format!("--- {} ---\n{}\n\n", att.label, att.body));
            }
            composed.push_str(&prompt_text);

            let mode = s.agent_mode;
            let active_id = projection::active_session_id(&s.editor, s.agent_active);

            // If the active session is currently running or waiting on approval,
            // queue the prompt for mid-flight steering instead of starting a new session.
            if let Some(id) = active_id
                && s.editor.agent.sessions.get(&id).is_some_and(|sess| {
                    matches!(
                        sess.status,
                        kernel::agent::AgentStatus::Running
                            | kernel::agent::AgentStatus::WaitingApproval
                    )
                })
            {
                s.editor.agent.queue_prompt(id, composed);
                s.message = "queued follow-up message for next turn".into();
                refresh(&weak, &mut s);
                return;
            }

            let can_continue = active_id
                .and_then(|id| s.editor.agent.sessions.get(&id))
                .map(|sess| {
                    sess.status != kernel::agent::AgentStatus::Running
                        && sess.status != kernel::agent::AgentStatus::WaitingApproval
                })
                .unwrap_or(false);

            let res = if can_continue && let Some(id) = active_id {
                kernel::agent::loop_::continue_session_with_mode(&mut s.editor, id, &composed, mode)
                    .map(|()| id)
            } else {
                kernel::agent::loop_::start_session_with_mode(&mut s.editor, &composed, mode)
            };
            match res {
                Ok(id) => {
                    s.message = format!("agent session {id}");
                    s.agent_open = true;
                    s.db_open = false;
                    s.build_open = false;
                    s.agent_manage_open = false;
                    s.agent_active = Some(id);
                }
                Err(e) => s.message = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_new_session(move || {
            let mut s = state.borrow_mut();
            s.agent_active = Some(0);
            s.agent_open = true;
            s.agent_manage_open = false;
            s.message = "started new conversation".into();
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_stop(move || {
            let mut s = state.borrow_mut();
            if let Some(id) = projection::running_session(&s.editor) {
                s.editor.agent.request_stop(id);
                s.message = "agent will stop after its current step".into();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_select_session(move |id| {
            let mut s = state.borrow_mut();
            let sid = id.max(0) as u64;
            s.agent_active = Some(sid);
            if let Some(sess) = s.editor.agent.sessions.get(&sid) {
                s.agent_mode = sess.mode;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_delete_session(move |id| {
            let mut s = state.borrow_mut();
            let sid = id.max(0) as u64;
            s.editor.agent.delete_session(sid);
            if s.agent_active == Some(sid) {
                s.agent_active = None;
            }
            kernel::agent::checkpoints::persist_sessions(&s.editor);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_session_search_changed(move |q| {
            let mut s = state.borrow_mut();
            s.agent_session_search = q.to_string();
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_toggle_expanded(move |idx| {
            let mut s = state.borrow_mut();
            let Some(id) = projection::active_session_id(&s.editor, s.agent_active) else {
                return;
            };
            let key = (id, idx.max(0) as usize);
            if !s.agent_expanded.remove(&key) {
                s.agent_expanded.insert(key);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_copy_code_block(move |idx| {
            let mut s = state.borrow_mut();
            if let Some(id) = projection::active_session_id(&s.editor, s.agent_active)
                && let Some(sess) = s.editor.agent.sessions.get(&id)
                && let Some(code) = projection::agent_markdown::extract_code_block(sess, idx)
            {
                s.editor.clipboard.set_text(&code);
                s.message = "code block copied".into();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_insert_code_block(move |idx| {
            let mut s = state.borrow_mut();
            let code = projection::active_session_id(&s.editor, s.agent_active)
                .and_then(|id| s.editor.agent.sessions.get(&id))
                .and_then(|sess| projection::agent_markdown::extract_code_block(sess, idx));
            if let Some(code) = code
                && let Some(key) = projection::focused_key(&s.editor)
                && let Some(arc) = s.editor.buffers.get(key).cloned()
            {
                let pos = s
                    .editor
                    .view_of_buffer(key)
                    .map(|v| v.cursor.offset)
                    .unwrap_or(0);
                let mut buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                let clamped = pos.min(buf.len());
                buf.insert(clamped, &code);
                s.editor.frame_dirty = true;
                s.message = "inserted code block into active buffer".into();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_approve(move || {
            let mut s = state.borrow_mut();
            if !kernel::agent::loop_::resolve_approval_with_policy(&mut s.editor, true, false) {
                s.message = "no agent action is waiting for approval".into();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_approve_session(move || {
            let mut s = state.borrow_mut();
            if !kernel::agent::loop_::resolve_approval_with_policy(&mut s.editor, true, true) {
                s.message = "no agent action is waiting for approval".into();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_decline(move || {
            let mut s = state.borrow_mut();
            if !kernel::agent::loop_::resolve_approval_with_policy(&mut s.editor, false, false) {
                s.message = "no agent action is waiting for approval".into();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_decline_with_feedback(move |reason| {
            let mut s = state.borrow_mut();
            if !kernel::agent::loop_::resolve_approval_with_feedback(
                &mut s.editor,
                false,
                false,
                Some(&reason),
            ) {
                s.message = "no agent action is waiting for approval".into();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_compact_session(move || {
            let mut s = state.borrow_mut();
            if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                match kernel::agent::session_ops::compact_session(&mut s.editor, id) {
                    Ok(msg) => s.message = msg,
                    Err(e) => s.message = e,
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_rewind_session(move || {
            let mut s = state.borrow_mut();
            if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                match kernel::agent::session_ops::rewind_to_turn(&mut s.editor, id, None) {
                    Ok(msg) => {
                        s.editor.frame_dirty = true;
                        s.message = msg;
                    }
                    Err(e) => s.message = e,
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_fork_session(move || {
            let mut s = state.borrow_mut();
            if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                match kernel::agent::session_ops::fork_session_at_turn(&mut s.editor, id, None) {
                    Ok(new_id) => {
                        s.agent_active = Some(new_id);
                        s.message = format!("forked into session {new_id}");
                    }
                    Err(e) => s.message = e,
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_continue_turns(move || {
            let mut s = state.borrow_mut();
            if let Some(id) = projection::active_session_id(&s.editor, s.agent_active)
                && let Err(e) = kernel::agent::loop_::continue_turns(&mut s.editor, id, 20)
            {
                s.message = e;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_open_file(move |path, modified| {
            let mut s = state.borrow_mut();
            if modified && let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                match kernel::agent::checkpoints::open_agent_diff(&mut s.editor, id, &path) {
                    Ok(()) => s.message.clear(),
                    Err(e) => s.message = e,
                }
            } else {
                let mut args = std::collections::HashMap::new();
                args.insert(
                    "path".to_string(),
                    kernel::command::args::ArgValue::Path(path.to_string()),
                );
                match kernel::command::execute_command(&mut s.editor, "open-file", &args) {
                    Ok(()) => s.message.clear(),
                    Err(e) => s.message = e,
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_revert_changes(move || {
            let mut s = state.borrow_mut();
            if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                match kernel::agent::checkpoints::revert_session_changes(&mut s.editor, id) {
                    Ok(n) => {
                        s.editor.frame_dirty = true;
                        s.message = format!("reverted {n} file(s) from agent session");
                    }
                    Err(e) => s.message = e,
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_execute_plan(move || {
            let mut s = state.borrow_mut();
            if let Some(id) = projection::active_session_id(&s.editor, s.agent_active) {
                s.agent_mode = kernel::agent::AgentMode::Agent;
                if let Err(e) = kernel::agent::loop_::execute_plan_session(&mut s.editor, id) {
                    s.message = e;
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_mode_changed(move |mode| {
            let mut s = state.borrow_mut();
            s.agent_mode = kernel::agent::AgentMode::from_str(&mode);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_fix_problem(move |path, line, msg| {
            let mut s = state.borrow_mut();
            if let Some(att) = super::agent_context::file_attachment(&s, &path) {
                super::agent_context::push_unique_attachment(&mut s, att);
            }
            s.agent_open = true;
            s.db_open = false;
            s.build_open = false;
            s.agent_mode = kernel::agent::AgentMode::Agent;
            if let Some(app) = weak.upgrade() {
                app.set_agent_prompt(format!("Fix the diagnostic at {path}:{line}: {msg}").into());
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_resized(move |delta| {
            let mut s = state.borrow_mut();
            s.agent_dock_width = (s.agent_dock_width + delta).clamp(280.0, 640.0);
            refresh(&weak, &mut s);
        });
    }
}
