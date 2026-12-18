/// Persistent state — command history, marks, recent projects, and user
/// session state.  History/marks/projects live in the state dir
/// (`state_dir()`); user settings and secrets live in the config dir
/// (`super::settings`, `super::secrets`).
use std::path::PathBuf;

pub use super::settings::{config_dir, load_settings, save_settings};

/// Return the Magma state directory (~/.magma), creating it if needed.
pub fn state_dir() -> PathBuf {
    let dir = dirs_data_dir().join("magma");
    logging::LogErr::log_err(std::fs::create_dir_all(&dir));
    dir
}

fn write_logged(path: impl AsRef<std::path::Path>, content: impl AsRef<[u8]>) {
    let path = path.as_ref();
    let bytes = content.as_ref();
    if let Ok(text) = std::str::from_utf8(bytes) {
        if let Err(e) = fs::atomic_write(&path.to_string_lossy(), text) {
            logging::error!("cannot write {}: {e}", path.display());
        }
    } else if let Err(e) = std::fs::write(path, bytes) {
        logging::error!("cannot write {}: {e}", path.display());
    }
}

fn dirs_data_dir() -> PathBuf {
    // Follow XDG or fall back to ~/.magma
    if let Ok(dir) = std::env::var("MAGMA_DIR") {
        return PathBuf::from(dir);
    }
    xdg_data_home()
        .or_else(home_fallback)
        .unwrap_or_else(|| PathBuf::from("~/.magma"))
}

#[cfg(target_os = "macos")]
fn home_fallback() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
}

#[cfg(not(target_os = "macos"))]
fn home_fallback() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".local").join("share"))
}

fn xdg_data_home() -> Option<PathBuf> {
    std::env::var("XDG_DATA_HOME").ok().map(PathBuf::from)
}

// ── Command-line history ─────────────────────────────────────────────

const HISTORY_FILE: &str = "history";

/// Load command history from `~/.magma/history`. Returns an empty vec on
/// first run or if the file is missing/corrupt.
pub fn load_command_history() -> Vec<String> {
    let path = state_dir().join(HISTORY_FILE);
    match std::fs::read_to_string(&path) {
        Ok(content) => content
            .lines()
            .map(|l| l.to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                logging::error!("reading {}: {e}", path.display());
            }
            Vec::new()
        }
    }
}

/// Save command history to `~/.magma/history` (last 500 entries), preserving
/// entries written by other Magma windows since this window loaded it.
pub fn save_command_history(history: &[String]) {
    let path = state_dir().join(HISTORY_FILE);
    let merged = merge_command_history(&load_command_history(), history);
    let content = merged.join("\n");
    write_logged(&path, &content);
}

/// Merge on-disk history with this window's in-memory history (last 500).
pub fn merge_command_history(disk: &[String], local: &[String]) -> Vec<String> {
    let mut merged: Vec<String> = disk.to_vec();
    for entry in local {
        if !entry.is_empty() && !merged.iter().any(|existing| existing == entry) {
            merged.push(entry.clone());
        }
    }
    if merged.len() > 500 {
        merged.drain(0..merged.len() - 500);
    }
    merged
}

// ── Marks persistence ────────────────────────────────────────────────

const MARKS_FILE: &str = "marks.json";

/// Persistent representation of a named mark.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PersistedMark {
    pub name: char,
    pub buffer_id: u64,
    pub byte_offset: usize,
}

/// Load persisted marks from `~/.magma/marks.json`.
pub fn load_marks() -> Vec<PersistedMark> {
    let path = state_dir().join(MARKS_FILE);
    match std::fs::read_to_string(&path) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                logging::error!("reading {}: {e}", path.display());
            }
            Vec::new()
        }
    }
}

/// Save marks to `~/.magma/marks.json`.
pub fn save_marks(marks: &[PersistedMark]) {
    let path = state_dir().join(MARKS_FILE);
    if let Ok(content) = serde_json::to_string(marks) {
        write_logged(&path, &content);
    }
}

// ── Session state ────────────────────────────────────────────────────

/// Persist the editor's session state (command history + marks).
/// Called once when the GUI exits.
pub fn save_session(editor: &super::Editor) {
    save_command_history(&editor.command_history);
    let marks: Vec<PersistedMark> = editor
        .marks
        .iter()
        .map(|(&name, &byte_offset)| PersistedMark {
            name,
            buffer_id: 0,
            byte_offset,
        })
        .collect();
    save_marks(&marks);
}

// ── Recent projects ──────────────────────────────────────────────────

const RECENT_PROJECTS_FILE: &str = "projects";

/// Load recent project paths (MRU first) from the state directory.
pub fn load_recent_projects() -> Vec<String> {
    let path = state_dir().join(RECENT_PROJECTS_FILE);
    std::fs::read_to_string(&path)
        .map(|content| {
            content
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Save recent project paths (MRU first) to the state directory.
pub fn save_recent_projects(projects: &[String]) {
    let path = state_dir().join(RECENT_PROJECTS_FILE);
    write_logged(&path, projects.join("\n"));
}

/// Merge on-disk recent projects with this window's list, optionally placing
/// `front` at the head (MRU first, deduplicated, capped at 50).
pub fn merge_recent_projects(
    disk: &[String],
    local: &[String],
    front: Option<&str>,
) -> Vec<String> {
    let mut merged = Vec::new();
    let mut push_unique = |p: &str| {
        if !p.is_empty() && !merged.iter().any(|existing: &String| existing == p) {
            merged.push(p.to_string());
        }
    };
    if let Some(p) = front {
        push_unique(p);
    }
    for p in disk {
        push_unique(p);
    }
    for p in local {
        push_unique(p);
    }
    merged.truncate(50);
    merged
}

/// The most recently opened project that still exists on disk — the one to
/// reopen at startup, skipping any paths that have since been moved or deleted.
pub fn most_recent_existing_project(projects: &[String]) -> Option<String> {
    projects
        .iter()
        .find(|p| std::path::Path::new(p).is_dir())
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_recent_projects_preserves_other_windows_entries() {
        let disk = vec!["/proj/b".to_string(), "/proj/a".to_string()];
        let local = vec!["/proj/a".to_string()];
        let merged = merge_recent_projects(&disk, &local, Some("/proj/c"));
        assert_eq!(merged, vec!["/proj/c", "/proj/b", "/proj/a"]);
    }

    #[test]
    fn merge_command_history_preserves_other_windows_commands() {
        let disk = vec!["open-file".to_string(), "vc-status".to_string()];
        let local = vec!["open-file".to_string(), "save-buffer".to_string()];
        let merged = merge_command_history(&disk, &local);
        assert_eq!(merged, vec!["open-file", "vc-status", "save-buffer"]);
    }
}
