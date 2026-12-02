//! External file-change handling for open buffers (docs/core-redesign.md §5).
//!
//! `FileWatcher` reports disk writes; this module keeps open buffers honest:
//! an unmodified buffer auto-reverts to the disk text (cursor line/column
//! preserved, undoable), a modified buffer is never clobbered — the user
//! gets a warning instead, and saving stays an explicit choice.

use crate::state::Editor;

/// A pending external-change conflict on an open buffer with unsaved edits.
/// The UI prompts the user to either load the disk version or keep Magma's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileConflict {
    pub buf_key: usize,
    pub name: String,
    pub path: String,
}

/// Queue a conflict for `buf_key` if one is not already pending.  Returns
/// `true` when newly queued (so callers only log/notify once across rapid
/// watcher bursts).
pub fn queue_conflict(ed: &mut Editor, buf_key: usize, name: String, path: String) -> bool {
    if ed.chrome.file_conflicts.iter().any(|c| c.buf_key == buf_key) {
        return false;
    }
    ed.chrome.file_conflicts.push(FileConflict {
        buf_key,
        name: name.clone(),
        path,
    });
    ed.show_message(
        crate::state::MessageKind::Error,
        format!(
            "{name} changed on disk and has unsaved edits — saving will overwrite the disk file"
        ),
    );
    ed.frame_dirty = true;
    true
}

/// Drop any pending external-change conflict for `buf_key`.
pub fn clear_conflict(ed: &mut Editor, buf_key: usize) {
    ed.chrome.file_conflicts.retain(|c| c.buf_key != buf_key);
}

/// Resolve a conflict by loading the current disk contents into `buf_key`
/// (preserving cursor line/column, recorded as a single undoable step).
pub fn resolve_conflict_reload(ed: &mut Editor, buf_key: usize) {
    let conflict = ed
        .chrome.file_conflicts
        .iter()
        .position(|c| c.buf_key == buf_key)
        .map(|i| ed.chrome.file_conflicts.remove(i));
    let path = conflict.map(|c| c.path).or_else(|| {
        ed.buffers
            .get(buf_key)
            .and_then(|arc| arc.lock().unwrap_or_else(|e| e.into_inner()).path.clone())
    });
    let Some(path) = path else {
        return;
    };
    let content = std::fs::read_to_string(&path).map_err(|e| e.to_string());
    apply_reload_inner(ed, buf_key, content, true);
}

/// Resolve a conflict by keeping Magma's in-memory edits untouched.
pub fn resolve_conflict_keep(ed: &mut Editor, buf_key: usize) {
    let name = ed
        .chrome.file_conflicts
        .iter()
        .position(|c| c.buf_key == buf_key)
        .map(|i| ed.chrome.file_conflicts.remove(i).name);
    if let Some(name) = name {
        ed.show_message(
            crate::state::MessageKind::Info,
            format!("Kept Magma version of {name}"),
        );
    }
    ed.frame_dirty = true;
}

/// Slab key of the open buffer whose path canonicalizes to `disk_path`.
/// Checks literal equality first (zero syscalls) and caches canonicalized
/// buffer paths so watcher bursts don't repeat `canonicalize` syscalls for
/// every open buffer on every event.
pub fn buffer_at_path(ed: &Editor, disk_path: &str) -> Option<usize> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static CANON_CACHE: LazyLock<Mutex<HashMap<String, String>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));

    ed.buffers.iter().find_map(|(key, arc)| {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        let p = buf.path.as_ref()?;
        if p == disk_path {
            return Some(key);
        }
        if let Ok(cache) = CANON_CACHE.lock()
            && let Some(cached) = cache.get(p)
        {
            return (cached == disk_path).then_some(key);
        }
        let canon = match std::fs::canonicalize(p) {
            Ok(c) => {
                let s = c.to_string_lossy().into_owned();
                if let Ok(mut cache) = CANON_CACHE.lock() {
                    if cache.len() > 2048 {
                        cache.clear();
                    }
                    cache.insert(p.clone(), s.clone());
                }
                s
            }
            Err(_) => p.clone(),
        };
        (canon == disk_path).then_some(key)
    })
}

/// React to a watcher event for `disk_path`.  Cheap enough for the
/// foreground thread: one canonicalize per open buffer, no I/O beyond the
/// reload read itself.
pub fn handle_file_changed(ed: &mut Editor, disk_path: &str, kind: &str) {
    let Some(buf_key) = buffer_at_path(ed, disk_path) else {
        return;
    };

    if kind == "removed" {
        ed.show_message(
            crate::state::MessageKind::Error,
            format!("{disk_path} was removed on disk"),
        );
        return;
    }

    // Suppress OS watcher echoes of our own in-flight or just-completed save.
    if ed.io.saves_in_flight.contains_key(&buf_key) || ed.io.is_recent_save(buf_key) {
        return;
    }

    let (dirty, name) = ed
        .buffers
        .get(buf_key)
        .map(|arc| {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            (buf.modified(), buf.name.clone())
        })
        .unwrap_or((false, String::new()));

    if dirty {
        queue_conflict(ed, buf_key, name, disk_path.to_string());
        return;
    }

    let path = disk_path.to_string();
    match ed.background.clone() {
        Some(bg) => {
            let sender = bg.sender.clone();
            bg.spawn_blocking(move || {
                let content = std::fs::read_to_string(&path).map_err(|e| e.to_string());
                logging::LogErr::log_warn(
                    sender
                        .send(crate::runtime::BackgroundEvent::BufferReloaded { buf_key, content }),
                );
            });
        }
        // Without a pool (tests, embedders) the read is cheap enough to do
        // inline on the caller's thread.
        None => {
            let content = std::fs::read_to_string(&path).map_err(|e| e.to_string());
            apply_reload(ed, buf_key, content);
        }
    }
}

/// Apply a completed disk read to an open buffer.  `Ok` content that
/// matches the buffer is a watcher echo of our own save — no transaction,
/// just the clean mark.
pub fn apply_reload(ed: &mut Editor, buf_key: usize, content: Result<String, String>) {
    apply_reload_inner(ed, buf_key, content, false);
}

fn apply_reload_inner(
    ed: &mut Editor,
    buf_key: usize,
    content: Result<String, String>,
    force: bool,
) {
    let content = match content {
        Ok(c) => c,
        Err(e) => {
            ed.show_message(
                crate::state::MessageKind::Error,
                format!("reload failed: {e}"),
            );
            return;
        }
    };

    let identical = ed.buffers.get(buf_key).is_some_and(|arc| {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        buf.slice(0, buf.len()) == content
    });
    if identical {
        if let Some(arc) = ed.buffers.get(buf_key) {
            let rev = arc.lock().unwrap_or_else(|e| e.into_inner()).revision();
            arc.lock()
                .unwrap_or_else(|e| e.into_inner())
                .mark_saved_at(rev);
        }
        clear_conflict(ed, buf_key);
        return;
    }

    // Re-check dirtiness at apply time unless the user explicitly chose
    // "Load from Disk": the event-time check happened before the background
    // read, and keystrokes landing in between must not be clobbered (PM-09).
    if !force {
        let (dirty, name, path) = ed
            .buffers
            .get(buf_key)
            .map(|arc| {
                let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                (
                    buf.modified(),
                    buf.name.clone(),
                    buf.path.clone().unwrap_or_default(),
                )
            })
            .unwrap_or((false, String::new(), String::new()));
        if dirty {
            queue_conflict(ed, buf_key, name, path);
            return;
        }
    }

    let Some(view) = ed.view_of_buffer(buf_key) else {
        return;
    };
    let (line, column) = {
        let buf = view.buffer.lock().unwrap_or_else(|e| e.into_inner());
        let p = buf.position_of(view.cursor.offset);
        (p.line, p.column)
    };

    let len = view.buffer.lock().unwrap_or_else(|e| e.into_inner()).len();
    if let Some(view) = ed.view_of_buffer_mut(buf_key) {
        view.replace(0, len, &content);
    }

    // Restore the cursor by line/char-column on the new text — a
    // full-buffer replace would otherwise transform the cursor anchor to
    // the end of the replacement.
    if let Some(view) = ed.view_of_buffer_mut(buf_key) {
        let offset = {
            let buf = view.buffer.lock().unwrap_or_else(|e| e.into_inner());
            let l = line.min(buf.line_count().saturating_sub(1));
            let start = buf.line_start_offset(l).unwrap_or(0);
            let end = buf.line_start_offset(l + 1).unwrap_or(buf.len());
            let line_text = buf.slice(start, end);
            start
                + line_text
                    .chars()
                    .take_while(|c| *c != '\n')
                    .take(column)
                    .map(|c| c.len_utf8())
                    .sum::<usize>()
        };
        view.set_cursor(offset);
    }
    if let Some(arc) = ed.buffers.get(buf_key) {
        let rev = arc.lock().unwrap_or_else(|e| e.into_inner()).revision();
        arc.lock()
            .unwrap_or_else(|e| e.into_inner())
            .mark_saved_at(rev);
    }
    ed.frame_dirty = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_echo_during_inflight_or_recent_save_does_not_warn() {
        let dir = std::env::temp_dir().join(format!(
            "magma-reload-echo-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("nothing.txt");
        std::fs::write(&file, "v1\n").unwrap();
        let canon = std::fs::canonicalize(&file)
            .unwrap()
            .to_string_lossy()
            .into_owned();

        let mut ed = Editor::new(Box::new(crate::storage::disk::DiskFileSystem::new()));
        let key = ed.create_buffer_from_str("nothing.txt", "v1\n");
        {
            let arc = ed.buffers.get(key).unwrap();
            let mut buf = arc.lock().unwrap();
            buf.path = Some(canon.clone());
            buf.insert(0, "edit ");
        }

        // In-flight save suppresses the watcher conflict warning.
        ed.io.saves_in_flight.insert(key, 1);
        handle_file_changed(&mut ed, &canon, "modified");
        assert!(ed.status_message.is_none(), "in-flight save must not warn");

        // Just-completed save also suppresses late FSEvents echoes.
        ed.io.saves_in_flight.remove(&key);
        ed.io.record_recent_save(key);
        handle_file_changed(&mut ed, &canon, "modified");
        assert!(
            ed.status_message.is_none(),
            "recent save echo must not warn"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
