//! Remote Workspaces dialog callbacks (SSH, Devcontainers, WSL).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{AppState, AppWindow, RemoteTargetRow, sync::refresh};

pub(crate) fn open(s: &mut AppState) {
    s.remote_visible = true;
    s.editor.frame_dirty = true;
}

pub(crate) fn sync(app: &AppWindow, s: &AppState) {
    app.set_remote_dialog_visible(s.remote_visible);
    let active = s
        .editor
        .remote
        .active()
        .map(|t| format!("{}:{}", t.kind.kind_name(), t.label))
        .unwrap_or_default();
    app.set_status_remote(active.as_str().into());
    app.set_remote_active_label(active.into());
    app.set_remote_status_note(s.remote_note.as_str().into());
    let rows: Vec<RemoteTargetRow> = s
        .editor
        .remote
        .list()
        .into_iter()
        .map(|t| RemoteTargetRow {
            id: t.id.clone().into(),
            label: t.label.clone().into(),
            kind: t.kind.kind_name().into(),
            root: t.remote_root.clone().into(),
            connected: t.connected,
        })
        .collect();
    app.set_remote_targets(ModelRc::new(VecModel::from(rows)));
}

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_remote_open(move || {
            let mut s = state.borrow_mut();
            open(&mut s);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_remote_connect(move |uri| {
            let mut s = state.borrow_mut();
            let mut args = HashMap::new();
            args.insert("uri".to_string(), ArgValue::String(uri.to_string()));
            match execute_command(&mut s.editor, "remote-connect", &args) {
                Ok(()) => s.remote_note = format!("Connected to {uri}"),
                Err(e) => s.remote_note = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_remote_detect_devcontainer(move || {
            let mut s = state.borrow_mut();
            match execute_command(&mut s.editor, "remote-detect-devcontainer", &HashMap::new()) {
                Ok(()) => s.remote_note = "Scanned .devcontainer/devcontainer.json".into(),
                Err(e) => s.remote_note = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_remote_disconnect(move |id| {
            let mut s = state.borrow_mut();
            let mut args = HashMap::new();
            args.insert("id".to_string(), ArgValue::String(id.to_string()));
            let _ = execute_command(&mut s.editor, "remote-disconnect", &args);
            s.remote_note = "Disconnected".into();
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_remote_close(move || {
            let mut s = state.borrow_mut();
            s.remote_visible = false;
            refresh(&weak, &mut s);
        });
    }
}
