//! Spawning independent Magma windows (process-per-window).

use std::path::Path;
use std::process::{Command, Stdio};

use crate::AppState;

/// Launch a fresh Magma process, optionally opening `project` directly.
/// Each window runs in its own process with isolated editor state and Janet VM.
pub(crate) fn spawn_new_window(project: Option<&Path>) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("cannot locate magma executable: {e}"))?;
    let mut cmd = Command::new(&exe);
    if let Some(dir) = project {
        cmd.arg(dir);
    }
    cmd.stdin(Stdio::null());
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot open new window ({}): {e}", exe.display()))
}

pub(crate) fn open_new_window(s: &mut AppState) {
    match spawn_new_window(None) {
        Ok(()) => s.message.clear(),
        Err(e) => s.message = e,
    }
}

pub(crate) fn open_project_new_window_dialog(s: &mut AppState) {
    let Some(dir) = rfd::FileDialog::new().pick_folder() else {
        return;
    };
    match spawn_new_window(Some(&dir)) {
        Ok(()) => s.message.clear(),
        Err(e) => s.message = e,
    }
}

pub(crate) fn handle_request(s: &mut AppState, request: &str) -> bool {
    if request == "new-window" {
        open_new_window(s);
        return true;
    }
    if request == "open-project-new-window-dialog" {
        open_project_new_window_dialog(s);
        return true;
    }
    if let Some(path) = request.strip_prefix("new-window:") {
        match spawn_new_window(Some(Path::new(path))) {
            Ok(()) => s.message.clear(),
            Err(e) => s.message = e,
        }
        return true;
    }
    false
}
