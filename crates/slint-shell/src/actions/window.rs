//! Spawning independent Magma windows (process-per-window) and tracking
//! live GUI windows so closing a project only returns to the Welcome page
//! when no other Magma window is open.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::AppState;

/// RAII marker for a live GUI window in `<state_dir>/windows/<pid>`.
pub(crate) struct WindowGuard {
    path: PathBuf,
}

impl Drop for WindowGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn windows_dir() -> PathBuf {
    kernel::state::persist::state_dir().join("windows")
}

pub(crate) fn register_current_window() -> WindowGuard {
    register_window_in(&windows_dir(), std::process::id())
}

pub(crate) fn unregister_current_window() {
    let _ = std::fs::remove_file(windows_dir().join(std::process::id().to_string()));
}

pub(crate) fn has_other_live_windows() -> bool {
    has_other_live_windows_in(&windows_dir(), std::process::id())
}

fn register_window_in(dir: &Path, pid: u32) -> WindowGuard {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join(pid.to_string());
    let _ = std::fs::write(&path, "");
    WindowGuard { path }
}

fn has_other_live_windows_in(dir: &Path, self_pid: u32) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut found_other = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(pid) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|&p| p > 0)
        else {
            continue;
        };
        if pid == self_pid {
            continue;
        }
        if is_process_alive(pid) {
            found_other = true;
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
    found_other
}

#[cfg(unix)]
fn is_process_alive(pid: u32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let Ok(pid_i32) = i32::try_from(pid) else {
        return false;
    };
    if unsafe { kill(pid_i32, 0) } == 0 {
        return true;
    }
    const EPERM: i32 = 1;
    std::io::Error::last_os_error().raw_os_error() == Some(EPERM)
}

#[cfg(not(unix))]
fn is_process_alive(pid: u32) -> bool {
    pid == std::process::id()
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "magma-win-reg-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn single_registered_window_reports_no_other_live_windows() {
        let dir = temp_dir("single");
        let self_pid = std::process::id();
        let guard = register_window_in(&dir, self_pid);
        assert!(!has_other_live_windows_in(&dir, self_pid));
        assert!(guard.path.exists());
        drop(guard);
        assert!(!dir.join(self_pid.to_string()).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_other_live_window_and_prunes_dead_markers() {
        let dir = temp_dir("multi");
        let live_pid = std::process::id();
        let dead_pid = 99_999_999u32;
        let _live = register_window_in(&dir, live_pid);
        let dead_path = dir.join(dead_pid.to_string());
        std::fs::write(&dead_path, "").unwrap();

        // From a different window's perspective, `live_pid` is another live window.
        assert!(has_other_live_windows_in(&dir, live_pid.wrapping_add(1)));
        assert!(!dead_path.exists(), "stale dead-process marker must be pruned");

        // From `live_pid`'s own perspective, no other live window remains.
        assert!(!has_other_live_windows_in(&dir, live_pid));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
