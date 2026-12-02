//! Reversible filesystem operations for the project tree.
//!
//! Rename, delete, create-file, and create-dir all record an entry here so
//! `file-op-undo` and `file-op-redo` can reverse or replay them.  Deleted
//! entries are moved into a per-process staging directory rather than
//! unlinked immediately, so undoing a delete restores files and non-empty
//! directories intact.

use std::path::{Path, PathBuf};

use crate::project::tree::relative_to_project;
use crate::state::Editor;

const MAX_HISTORY: usize = 64;

#[derive(Debug, Clone)]
pub enum FileOp {
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    Delete {
        original: PathBuf,
        staged: PathBuf,
        is_dir: bool,
    },
    CreateFile {
        path: PathBuf,
        staged: PathBuf,
    },
    CreateDir {
        path: PathBuf,
        staged: PathBuf,
    },
    Batch {
        label: String,
        ops: Vec<FileOp>,
    },
}

impl FileOp {
    pub fn label(&self) -> String {
        match self {
            FileOp::Rename { from, to } => format!("rename {} → {}", basename(from), basename(to),),
            FileOp::Delete { original, .. } => format!("delete {}", basename(original)),
            FileOp::CreateFile { path, .. } => format!("create {}", basename(path)),
            FileOp::CreateDir { path, .. } => format!("create folder {}", basename(path)),
            FileOp::Batch { label, .. } => label.clone(),
        }
    }
}

#[derive(Debug)]
pub struct FileOpHistory {
    undo_stack: Vec<FileOp>,
    redo_stack: Vec<FileOp>,
    stage_dir: PathBuf,
    next_id: u64,
}

impl Default for FileOpHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl FileOpHistory {
    pub fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let stage_dir =
            std::env::temp_dir().join(format!("magma-fileops-{}-{nonce}", std::process::id()));
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            stage_dir,
            next_id: 0,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn next_stage_path(&mut self, original: &Path) -> PathBuf {
        self.next_id += 1;
        let name = basename(original);
        self.stage_dir.join(format!("{}-{name}", self.next_id))
    }

    pub fn push(&mut self, op: FileOp) {
        for discarded in self.redo_stack.drain(..) {
            cleanup_staged(&discarded);
        }
        self.undo_stack.push(op);
        if self.undo_stack.len() > MAX_HISTORY {
            let oldest = self.undo_stack.remove(0);
            cleanup_staged(&oldest);
        }
    }
}

impl Drop for FileOpHistory {
    fn drop(&mut self) {
        if self.stage_dir.exists() {
            let _ = std::fs::remove_dir_all(&self.stage_dir);
        }
    }
}

fn cleanup_staged(op: &FileOp) {
    match op {
        FileOp::Delete { staged, .. }
        | FileOp::CreateFile { staged, .. }
        | FileOp::CreateDir { staged, .. } => {
            if staged.is_dir() {
                let _ = std::fs::remove_dir_all(staged);
            } else if staged.exists() {
                let _ = std::fs::remove_file(staged);
            }
        }
        FileOp::Batch { ops, .. } => {
            for child in ops {
                cleanup_staged(child);
            }
        }
        FileOp::Rename { .. } => {}
    }
}

fn basename(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Move a file or directory from `from` to `to`, creating parent directories
/// and falling back to recursive copy + remove across filesystems.
pub fn move_entry(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    }
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            if from.is_dir() {
                copy_dir_recursive(from, to)
                    .map_err(|e| format!("Cannot move {}: {e}", from.display()))?;
                std::fs::remove_dir_all(from)
                    .map_err(|e| format!("Cannot remove {}: {e}", from.display()))?;
                Ok(())
            } else if from.is_file() {
                std::fs::copy(from, to).map_err(|e| {
                    format!("Cannot move {}: {e} (rename: {rename_err})", from.display())
                })?;
                std::fs::remove_file(from)
                    .map_err(|e| format!("Cannot remove {}: {e}", from.display()))?;
                Ok(())
            } else {
                Err(format!("Cannot move {}: {rename_err}", from.display()))
            }
        }
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Rewrite open buffer paths after a file or directory rename.
pub fn retarget_buffers(editor: &mut Editor, from: &Path, to: &Path) {
    let from_str = from.to_string_lossy();
    let to_str = to.to_string_lossy();
    let from_prefix = format!("{}/", from_str.trim_end_matches('/'));
    let to_prefix = format!("{}/", to_str.trim_end_matches('/'));

    for (_, arc) in editor.buffers.iter() {
        let mut buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        let Some(current) = buf.path.clone() else {
            continue;
        };
        if current == from_str.as_ref() {
            buf.path = Some(to_str.to_string());
            if let Some(name) = to.file_name() {
                buf.name = name.to_string_lossy().into_owned();
            }
        } else if let Some(rest) = current.strip_prefix(&from_prefix) {
            buf.path = Some(format!("{to_prefix}{rest}"));
        }
    }
}

/// Close open buffers pointing at `path` (or inside `path/` if it is a dir).
pub fn close_buffers_under(editor: &mut Editor, path: &Path) {
    let target = path.to_string_lossy();
    let prefix = format!("{}/", target.trim_end_matches('/'));
    let doomed: Vec<usize> = editor
        .buffers
        .iter()
        .filter(|(_, arc)| {
            arc.lock()
                .unwrap_or_else(|e| e.into_inner())
                .path
                .as_deref()
                .is_some_and(|p| p == target.as_ref() || p.starts_with(&prefix))
        })
        .map(|(k, _)| k)
        .collect();
    for key in doomed {
        for pane in editor.view_tree.panes_mut() {
            if pane.buffer_id == Some(key) {
                pane.buffer_id = None;
            }
        }
        let _ = editor.buffers.try_remove(key);
        editor.views.remove(&key);
    }
}

/// Update `project.files` synchronously after a filesystem mutation so the
/// project tree reflects the change on the very next frame.
pub fn sync_project_files_add(editor: &mut Editor, abs_path: &Path) {
    let Some(root) = editor.project_manager.project.root.clone() else {
        return;
    };
    let mut added = Vec::new();
    let mut added_dir: Option<String> = None;
    if abs_path.is_dir() {
        let rel = relative_to_project(Some(&root), &abs_path.to_string_lossy());
        if !rel.is_empty() {
            added_dir = Some(rel);
        }
        collect_files_recursive(abs_path, &root, &mut added);
    } else if abs_path.is_file() {
        let rel = relative_to_project(Some(&root), &abs_path.to_string_lossy());
        if !rel.is_empty() {
            added.push(rel);
        }
    }
    let proj = &mut editor.project_manager.project;
    if let Some(dir) = added_dir {
        proj.dirs.insert(dir);
    }
    for rel in added {
        if proj.files_hash.insert(rel.clone()) {
            proj.files.push(rel);
        }
    }
    proj.files_epoch += 1;
}

pub fn sync_project_files_remove(editor: &mut Editor, abs_path: &Path) {
    let Some(root) = editor.project_manager.project.root.clone() else {
        return;
    };
    let rel = relative_to_project(Some(&root), &abs_path.to_string_lossy());
    if rel.is_empty() {
        return;
    }
    let prefix = format!("{rel}/");
    let proj = &mut editor.project_manager.project;
    proj.files.retain(|f| f != &rel && !f.starts_with(&prefix));
    proj.files_hash
        .retain(|f| f != &rel && !f.starts_with(&prefix));
    proj.dirs.retain(|d| d != &rel && !d.starts_with(&prefix));
    proj.ignored_files
        .retain(|f| f != &rel && !f.starts_with(&prefix));
    proj.files_epoch += 1;
}

pub fn sync_project_files_rename(editor: &mut Editor, from: &Path, to: &Path) {
    let Some(root) = editor.project_manager.project.root.clone() else {
        return;
    };
    let rel_from = relative_to_project(Some(&root), &from.to_string_lossy());
    let rel_to = relative_to_project(Some(&root), &to.to_string_lossy());
    if rel_from.is_empty() || rel_to.is_empty() {
        return;
    }
    let prefix_from = format!("{rel_from}/");
    let prefix_to = format!("{rel_to}/");
    let proj = &mut editor.project_manager.project;
    for f in &mut proj.files {
        if *f == rel_from {
            *f = rel_to.clone();
        } else if let Some(rest) = f.strip_prefix(&prefix_from) {
            *f = format!("{prefix_to}{rest}");
        }
    }
    proj.files_hash = proj.files.iter().cloned().collect();
    proj.dirs = proj
        .dirs
        .iter()
        .map(|d| {
            if d == &rel_from {
                rel_to.clone()
            } else if let Some(rest) = d.strip_prefix(&prefix_from) {
                format!("{prefix_to}{rest}")
            } else {
                d.clone()
            }
        })
        .collect();
    proj.files_epoch += 1;
}

fn collect_files_recursive(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_recursive(&p, root, out);
        } else {
            let rel = relative_to_project(Some(root), &p.to_string_lossy());
            if !rel.is_empty() {
                out.push(rel);
            }
        }
    }
}

/// Delete multiple paths as one atomic undoable batch (skipping paths nested
/// under another path already in the batch).
pub fn delete_batch(editor: &mut Editor, raw_paths: &[String]) -> Result<usize, String> {
    let root = editor.project_manager.project.root.clone();
    let mut resolved: Vec<PathBuf> = raw_paths
        .iter()
        .filter(|p| !p.is_empty())
        .map(|raw| PathBuf::from(crate::project::resolve_path(root.as_deref(), raw)))
        .collect();
    resolved.sort_by_key(|p| p.as_os_str().len());

    // Drop any path whose ancestor directory is already in the batch.
    let mut top_level: Vec<PathBuf> = Vec::new();
    for p in resolved {
        if !top_level
            .iter()
            .any(|parent| p == *parent || p.starts_with(parent))
        {
            top_level.push(p);
        }
    }
    if top_level.is_empty() {
        return Ok(0);
    }

    let mut ops = Vec::with_capacity(top_level.len());
    for path in top_level {
        if !path.exists() {
            continue;
        }
        let is_dir = path.is_dir();
        let staged = editor.file_ops.next_stage_path(&path);
        move_entry(&path, &staged)?;
        close_buffers_under(editor, &path);
        sync_project_files_remove(editor, &path);
        ops.push(FileOp::Delete {
            original: path,
            staged,
            is_dir,
        });
    }

    let count = ops.len();
    if count == 1 {
        editor.file_ops.push(ops.pop().unwrap());
    } else if count > 1 {
        editor.file_ops.push(FileOp::Batch {
            label: format!("delete {count} items"),
            ops,
        });
    }
    editor.frame_dirty = true;
    Ok(count)
}

fn undo_single(editor: &mut Editor, op: &FileOp) -> Result<(), String> {
    match op {
        FileOp::Rename { from, to } => {
            if !to.exists() {
                Err(format!(
                    "Cannot undo rename: {} no longer exists",
                    to.display()
                ))
            } else if from.exists() {
                Err(format!(
                    "Cannot undo rename: {} already exists",
                    from.display()
                ))
            } else {
                move_entry(to, from)?;
                retarget_buffers(editor, to, from);
                sync_project_files_rename(editor, to, from);
                Ok(())
            }
        }
        FileOp::Delete {
            original, staged, ..
        } => {
            if !staged.exists() {
                Err(format!(
                    "Cannot undo delete: staged backup missing for {}",
                    basename(original)
                ))
            } else if original.exists() {
                Err(format!(
                    "Cannot undo delete: {} already exists",
                    original.display()
                ))
            } else {
                move_entry(staged, original)?;
                sync_project_files_add(editor, original);
                Ok(())
            }
        }
        FileOp::CreateFile { path, staged } | FileOp::CreateDir { path, staged } => {
            if !path.exists() {
                Err(format!(
                    "Cannot undo create: {} no longer exists",
                    path.display()
                ))
            } else {
                move_entry(path, staged)?;
                close_buffers_under(editor, path);
                sync_project_files_remove(editor, path);
                Ok(())
            }
        }
        FileOp::Batch { ops, .. } => {
            for child in ops.iter().rev() {
                undo_single(editor, child)?;
            }
            Ok(())
        }
    }
}

fn redo_single(editor: &mut Editor, op: &FileOp) -> Result<(), String> {
    match op {
        FileOp::Rename { from, to } => {
            if !from.exists() {
                Err(format!(
                    "Cannot redo rename: {} no longer exists",
                    from.display()
                ))
            } else if to.exists() {
                Err(format!(
                    "Cannot redo rename: {} already exists",
                    to.display()
                ))
            } else {
                move_entry(from, to)?;
                retarget_buffers(editor, from, to);
                sync_project_files_rename(editor, from, to);
                Ok(())
            }
        }
        FileOp::Delete {
            original, staged, ..
        } => {
            if !original.exists() {
                Err(format!(
                    "Cannot redo delete: {} no longer exists",
                    original.display()
                ))
            } else {
                move_entry(original, staged)?;
                close_buffers_under(editor, original);
                sync_project_files_remove(editor, original);
                Ok(())
            }
        }
        FileOp::CreateFile { path, staged } => {
            if path.exists() {
                Err(format!(
                    "Cannot redo create: {} already exists",
                    path.display()
                ))
            } else if staged.exists() {
                move_entry(staged, path)?;
                sync_project_files_add(editor, path);
                Ok(())
            } else {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
                }
                std::fs::write(path, "")
                    .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
                sync_project_files_add(editor, path);
                Ok(())
            }
        }
        FileOp::CreateDir { path, staged } => {
            if path.exists() {
                Err(format!(
                    "Cannot redo create folder: {} already exists",
                    path.display()
                ))
            } else if staged.exists() {
                move_entry(staged, path)?;
                sync_project_files_add(editor, path);
                Ok(())
            } else {
                std::fs::create_dir_all(path)
                    .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
                sync_project_files_add(editor, path);
                Ok(())
            }
        }
        FileOp::Batch { ops, .. } => {
            for child in ops {
                redo_single(editor, child)?;
            }
            Ok(())
        }
    }
}

/// Undo the most recent file operation.  Returns a human-readable summary.
pub fn undo(editor: &mut Editor) -> Result<String, String> {
    let Some(op) = editor.file_ops.undo_stack.pop() else {
        return Err("Nothing to undo".to_string());
    };
    let summary = format!("Undid {}", op.label());
    match undo_single(editor, &op) {
        Ok(()) => {
            editor.file_ops.redo_stack.push(op);
            editor.frame_dirty = true;
            Ok(summary)
        }
        Err(e) => {
            editor.file_ops.undo_stack.push(op);
            Err(e)
        }
    }
}

/// Redo the most recently undone file operation.  Returns a human-readable summary.
pub fn redo(editor: &mut Editor) -> Result<String, String> {
    let Some(op) = editor.file_ops.redo_stack.pop() else {
        return Err("Nothing to redo".to_string());
    };
    let summary = format!("Redid {}", op.label());
    match redo_single(editor, &op) {
        Ok(()) => {
            editor.file_ops.undo_stack.push(op);
            editor.frame_dirty = true;
            Ok(summary)
        }
        Err(e) => {
            editor.file_ops.redo_stack.push(op);
            Err(e)
        }
    }
}
