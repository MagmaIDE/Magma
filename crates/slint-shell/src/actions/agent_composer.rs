//! Agent provider connection, model/reasoning picker, attachment, and `@` mention callbacks.

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::actions::agent_context::{
    active_buffer_attachment, diagnostics_attachment, file_attachment, git_diff_attachment,
    push_unique_attachment, selection_attachment, strip_trailing_mention, truncate_body,
};
use crate::app_state::AgentAttachment;
use crate::{AppState, AppWindow, sync::refresh};

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    // ── Provider connections ─────────────────────────────────────────────
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_connect_provider(move |id| {
            let mut s = state.borrow_mut();
            match kernel::agent::connections::begin_auth(&mut s.editor, &id) {
                Ok(()) => s.message.clear(),
                Err(e) => s.message = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_disconnect_provider(move |id| {
            let mut s = state.borrow_mut();
            kernel::agent::connections::disconnect(&mut s.editor, &id);
            s.message = format!("{id} disconnected");
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_submit_key(move |key| {
            let mut s = state.borrow_mut();
            match kernel::agent::connections::submit_api_key(&mut s.editor, &key) {
                Ok(()) => {
                    s.message.clear();
                    kernel::state::persist::save_settings(&s.editor);
                }
                Err(e) => s.message = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_open_url(move |url| {
            open_in_browser(&url);
            let mut s = state.borrow_mut();
            s.message.clear();
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_copy_code(move || {
            let mut s = state.borrow_mut();
            if let Some(pending) = &s.editor.agent_connections.pending
                && let kernel::agent::AuthInstruction::DeviceCode { user_code, .. } =
                    &pending.instruction
            {
                s.editor.clipboard.set_text(user_code);
                s.message = "verification code copied".into();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_onboarding_back(move || {
            let mut s = state.borrow_mut();
            kernel::agent::connections::cancel_auth(&mut s.editor);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_manage_providers(move || {
            let mut s = state.borrow_mut();
            s.agent_manage_open = true;
            refresh(&weak, &mut s);
        });
    }

    // ── Model / provider / reasoning pickers ─────────────────────────────
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_provider_selected(move |id| {
            let mut s = state.borrow_mut();
            s.editor
                .options
                .insert("agent.provider".into(), id.to_string());
            s.editor.options.remove("agent.model");
            s.editor.options.remove("agent.reasoning");
            if let Some(first) =
                kernel::agent::connections::selected_model_of(&s.editor).map(|m| m.id.clone())
            {
                s.editor.options.insert("agent.model".into(), first);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_model_changed(move |id| {
            let mut s = state.borrow_mut();
            s.editor
                .options
                .insert("agent.model".into(), id.to_string());
            s.editor.options.remove("agent.reasoning");
            kernel::state::persist::save_settings(&s.editor);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_model_search_changed(move |q| {
            let mut s = state.borrow_mut();
            s.agent_model_search = q.to_string();
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_reasoning_changed(move |label| {
            let mut s = state.borrow_mut();
            if let Some(level) = kernel::agent::connections::selected_model_of(&s.editor)
                .and_then(|m| {
                    m.reasoning
                        .levels()
                        .iter()
                        .find(|l| l.label == label.as_str())
                        .cloned()
                })
            {
                s.editor
                    .options
                    .insert("agent.reasoning".into(), level.id);
                kernel::state::persist::save_settings(&s.editor);
            }
            refresh(&weak, &mut s);
        });
    }

    // ── Context attachments & @ mentions ─────────────────────────────────
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_attach_active_buffer(move || {
            let mut s = state.borrow_mut();
            if let Some(att) = active_buffer_attachment(&mut s) {
                push_unique_attachment(&mut s, att);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_attach_selection(move || {
            let mut s = state.borrow_mut();
            match selection_attachment(&mut s) {
                Some(att) => push_unique_attachment(&mut s, att),
                None => s.message = "no text selected in active editor".into(),
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_attach_diagnostics(move || {
            let mut s = state.borrow_mut();
            match diagnostics_attachment(&mut s) {
                Some(att) => push_unique_attachment(&mut s, att),
                None => s.message = "no active diagnostics".into(),
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_attach_git_diff(move || {
            let mut s = state.borrow_mut();
            match git_diff_attachment(&mut s) {
                Some(att) => push_unique_attachment(&mut s, att),
                None => s.message = "no uncommitted git diff".into(),
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_attach_file(move || {
            let Some(path) = rfd::FileDialog::new().pick_file() else {
                return;
            };
            let mut s = state.borrow_mut();
            match std::fs::read_to_string(&path) {
                Ok(content) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.to_string_lossy().to_string());
                    push_unique_attachment(
                        &mut s,
                        AgentAttachment {
                            label: name,
                            body: truncate_body(&content),
                        },
                    );
                }
                Err(e) => s.message = format!("could not read {}: {e}", path.display()),
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_attach_remove(move |idx| {
            let mut s = state.borrow_mut();
            let idx = idx.max(0) as usize;
            if idx < s.agent_attachments.len() {
                s.agent_attachments.remove(idx);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_agent_mention_picked(move |id| {
            let mut s = state.borrow_mut();
            if id.starts_with('/') {
                if let Some(app) = weak.upgrade() {
                    app.set_agent_prompt(format!("{id} ").into());
                }
                refresh(&weak, &mut s);
                return;
            }
            let att = match id.as_str() {
                "@selection" => selection_attachment(&mut s),
                "@diagnostics" => diagnostics_attachment(&mut s),
                "@git-diff" => git_diff_attachment(&mut s),
                "@buffer" => active_buffer_attachment(&mut s),
                other => other
                    .strip_prefix("file:")
                    .and_then(|p| file_attachment(&s, p)),
            };
            if let Some(att) = att {
                push_unique_attachment(&mut s, att);
            }
            if let Some(app) = weak.upgrade() {
                let cleaned = strip_trailing_mention(&app.get_agent_prompt());
                app.set_agent_prompt(cleaned.into());
            }
            refresh(&weak, &mut s);
        });
    }
}

fn open_in_browser(url: &str) {
    #[cfg(target_os = "macos")]
    logging::LogErr::log_err(std::process::Command::new("open").arg(url).spawn());
    #[cfg(target_os = "linux")]
    logging::LogErr::log_err(std::process::Command::new("xdg-open").arg(url).spawn());
    #[cfg(target_os = "windows")]
    logging::LogErr::log_err(
        std::process::Command::new("cmd")
            .args(["/c", "start", "", url])
            .spawn(),
    );
}
