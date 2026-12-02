//! Tab projection — the editor-state view of what a tab strip shows.
//!
//! The frontend decides how a tab looks; this module decides which panes are
//! tabs, which label each carries, and that a side-by-side diff reads as one
//! tab.  Keeping it in the kernel lets headless code and kernel tests describe
//! tabs without naming a widget toolkit.

use crate::icons::IconKind;
use crate::state::Editor;
use crate::state::id::WindowId;

#[derive(Debug, Clone)]
pub struct TabModel {
    pub label: String,
    pub window_id: WindowId,
    pub modified: bool,
    pub closable: bool,
    pub icon: Option<IconKind>,
}

pub fn collect_tabs(editor: &Editor) -> Vec<TabModel> {
    let diff = editor.vc.diff_view.as_ref();
    let focused = editor.view_tree.focused_window();
    let mut out: Vec<TabModel> = Vec::new();
    let mut buf_to_tab_idx: std::collections::HashMap<usize, usize> =
        std::collections::HashMap::new();

    for pane in editor.view_tree.panes() {
        let Some(buf_id) = pane.buffer_id else {
            continue;
        };
        if let Some(view) = diff
            && pane.id == view.right
        {
            continue;
        }
        if let Some(view) = diff
            && pane.id == view.left
        {
            let short = view.path.rsplit('/').next().unwrap_or(&view.path);
            out.push(TabModel {
                label: format!("{short}:HEAD->TREE"),
                window_id: pane.id,
                modified: false,
                closable: true,
                icon: Some(IconKind::tinted("ui/diff", "diff-add")),
            });
            continue;
        }
        if let Some(&existing_idx) = buf_to_tab_idx.get(&buf_id) {
            if focused == Some(pane.id) {
                out[existing_idx].window_id = pane.id;
            }
            continue;
        }
        let (label, modified) = editor
            .buffers
            .get(buf_id)
            .map(|arc| {
                let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                (buf.name.clone(), buf.modified())
            })
            .unwrap_or_else(|| ("?".to_string(), false));
        let short = display_label(&label);
        let icon = (!label.starts_with('*'))
            .then(|| editor.icons.lookup(&short))
            .flatten()
            .cloned();
        buf_to_tab_idx.insert(buf_id, out.len());
        out.push(TabModel {
            label: short,
            window_id: pane.id,
            modified,
            closable: true,
            icon,
        });
    }
    out
}

/// The user-facing name of a buffer: internal names (`*make*(# make)`,
/// `*scratch*`) render as their subject (`make`, `scratch`); file buffers
/// keep their file name.  Tabs, the status bar, and pickers all show this.
pub fn display_label(raw: &str) -> String {
    let short = raw.rsplit('/').next().unwrap_or(raw);
    if !short.starts_with('*') {
        return short.to_string();
    }
    let inner = short.trim_start_matches('*').trim_end_matches('*');
    match inner.split_once('(') {
        Some((_, cmd)) => cmd
            .trim_end_matches(')')
            .trim_start_matches("# ")
            .trim()
            .to_string(),
        None => inner.to_string(),
    }
}

/// Close a tab. A pane belonging to the side-by-side diff closes the whole
/// pair; closing the last tab leaves an empty editor area rather than
/// resurrecting a scratch buffer.  The session flushes here so a closed tab
/// stays closed even if the app never exits cleanly.
pub fn close_tab(editor: &mut Editor, id: WindowId) {
    if let Some(view) = &editor.vc.diff_view
        && (view.left == id || view.right == id)
    {
        crate::command::builtin::vc_diff::close_diff(editor);
        return;
    }
    let was_last = editor.view_tree.panes().len() <= 1;
    editor.view_tree.close(id);
    if was_last && let Some(win) = editor.view_tree.focused_window_mut() {
        win.buffer_id = None;
    }
    editor.invalidation.mark(
        crate::render::damage::DirtyMask::SURFACE
            | crate::render::damage::DirtyMask::CHROME_TABS
            | crate::render::damage::DirtyMask::MINIMAP,
    );
    crate::session::save_if_project(editor);
}
