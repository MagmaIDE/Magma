//! Preview pane & Test Explorer projection: active `PreviewSession` + discovered
//! `TestItem`s → Slint properties.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;

use kernel::state::Editor;
use kernel::state::preview::{
    PreviewMode, ViewerKind, parse_csv_preview, parse_markdown_blocks,
};
use slint::{ModelRc, SharedString, VecModel};

use crate::{AppState, AppWindow, MarkdownBlockRow, MarkdownLinkRow, TestRow};

thread_local! {
    /// Signature of the last projected preview content so `refresh()` does not
    /// recreate Slint models (which resets ScrollView layout/scroll) on frames
    /// where the preview content has not changed.
    static LAST_PREVIEW_SIG: RefCell<Option<(u64, String, u64)>> = const { RefCell::new(None) };
    static LAST_TESTS_SIG: RefCell<Option<u64>> = const { RefCell::new(None) };
}

fn hash_content(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

pub(crate) fn current_buffer_id(ed: &Editor) -> Option<usize> {
    let win_id = ed.view_tree.focused_window()?;
    let pane = ed.view_tree.panes().iter().find(|p| p.id == win_id)?;
    pane.buffer_id
}

fn current_buffer_info(ed: &Editor) -> Option<(usize, String, String, String)> {
    let buf_id = current_buffer_id(ed)?;
    let arc = ed.buffers.get(buf_id)?;
    let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
    let path = buf.path.clone().unwrap_or_else(|| buf.name.clone());
    let content = buf.slice(0, buf.len()).to_string();
    Some((buf_id, path, buf.name.clone(), content))
}

/// Open or refresh the preview session tied to the currently focused buffer.
pub(crate) fn sync_current_buffer_preview(ed: &mut Editor, mode: PreviewMode) -> bool {
    let Some((buf_id, path, name, raw)) = current_buffer_info(ed) else {
        return false;
    };
    let Some(viewer) = ed.previews.viewer_for_path(&path).cloned() else {
        return false;
    };
    let title = format!("{} — {}", viewer.title, name);
    ed.previews
        .open_for_buffer(buf_id, viewer.kind, title, Some(path), raw, mode);
    true
}

pub(super) fn sync(app: &AppWindow, state: &mut AppState) {
    // ── Test Explorer (change-gated) ─────────────────────────────────────
    let mut th = DefaultHasher::new();
    for item in state.editor.tests.items() {
        item.id.hash(&mut th);
        item.status.as_str().hash(&mut th);
        item.line.hash(&mut th);
    }
    let tests_sig = th.finish();
    let tests_changed = LAST_TESTS_SIG.with(|c| *c.borrow() != Some(tests_sig));
    if tests_changed {
        LAST_TESTS_SIG.with(|c| *c.borrow_mut() = Some(tests_sig));
        let test_rows: Vec<TestRow> = state
            .editor
            .tests
            .items()
            .iter()
            .map(|item| TestRow {
                id: item.id.as_str().into(),
                name: item.name.as_str().into(),
                file: item.file.as_str().into(),
                line: item.line as i32,
                runner: item.runner.as_str().into(),
                status: item.status.as_str().into(),
            })
            .collect();
        app.set_bottom_tests_count(test_rows.len() as i32);
        app.set_test_rows(ModelRc::new(VecModel::from(test_rows)));
    }

    // ── Preview availability & live sync for previewable files ───────────
    let buf_info = current_buffer_info(&state.editor);
    let buf_id = buf_info.as_ref().map(|(id, _, _, _)| *id);
    let previewable = buf_info
        .as_ref()
        .is_some_and(|(_, path, _, _)| state.editor.previews.viewer_for_path(path).is_some());
    app.set_preview_available(previewable);

    if previewable && let Some(id) = buf_id {
        let buf_mode = state.editor.previews.mode_for_buffer(id);
        if buf_mode != PreviewMode::Editor {
            sync_current_buffer_preview(&mut state.editor, buf_mode);
        }
    }

    let ed = &state.editor;
    let active = buf_id
        .and_then(|id| ed.previews.session_for_buffer(id))
        .filter(|s| s.mode != PreviewMode::Editor)
        .or_else(|| ed.previews.standalone_session());

    let mode = active.map(|s| s.mode).unwrap_or(PreviewMode::Editor);
    app.set_preview_mode(mode.as_str().into());

    let Some(session) = active else {
        app.set_preview_open(false);
        LAST_PREVIEW_SIG.with(|c| *c.borrow_mut() = None);
        return;
    };

    app.set_preview_open(true);
    app.set_preview_kind(session.kind.as_str().into());
    app.set_preview_url(session.url.as_deref().unwrap_or("").into());
    app.set_preview_viewport(session.viewport.as_str().into());

    let sig = (
        session.id,
        session.kind.as_str().to_string(),
        hash_content(&session.content)
            ^ hash_content(session.source_path.as_deref().unwrap_or("")),
    );
    let changed = LAST_PREVIEW_SIG.with(|c| c.borrow().as_ref() != Some(&sig));
    if !changed {
        return;
    }
    LAST_PREVIEW_SIG.with(|c| *c.borrow_mut() = Some(sig));

    match session.kind {
        ViewerKind::Image | ViewerKind::Svg => {
            if let Some(path) = session.source_path.as_deref()
                && let Ok(img) = slint::Image::load_from_path(Path::new(path))
            {
                app.set_preview_image(img);
                app.set_preview_has_image(true);
                app.set_preview_body_text("".into());
            } else {
                app.set_preview_has_image(false);
                app.set_preview_body_text(session.content.as_str().into());
            }
            app.set_preview_csv_headers(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            app.set_preview_csv_rows(ModelRc::new(VecModel::from(
                Vec::<ModelRc<SharedString>>::new(),
            )));
            app.set_preview_md_blocks(ModelRc::new(VecModel::from(Vec::<MarkdownBlockRow>::new())));
        }
        ViewerKind::Csv => {
            app.set_preview_has_image(false);
            let parsed = parse_csv_preview(&session.content, 200);
            let headers: Vec<SharedString> = parsed.headers.into_iter().map(Into::into).collect();
            let rows: Vec<ModelRc<SharedString>> = parsed
                .rows
                .into_iter()
                .map(|r| {
                    let cells: Vec<SharedString> = r.into_iter().map(Into::into).collect();
                    ModelRc::new(VecModel::from(cells))
                })
                .collect();
            app.set_preview_csv_headers(ModelRc::new(VecModel::from(headers)));
            app.set_preview_csv_rows(ModelRc::new(VecModel::from(rows)));
            app.set_preview_md_blocks(ModelRc::new(VecModel::from(Vec::<MarkdownBlockRow>::new())));
            app.set_preview_body_text("".into());
        }
        ViewerKind::Markdown => {
            app.set_preview_has_image(false);
            app.set_preview_csv_headers(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            app.set_preview_csv_rows(ModelRc::new(VecModel::from(
                Vec::<ModelRc<SharedString>>::new(),
            )));
            let blocks: Vec<MarkdownBlockRow> = parse_markdown_blocks(&session.content)
                .into_iter()
                .map(|b| {
                    let cells: Vec<SharedString> = b.cells.into_iter().map(Into::into).collect();
                    let links: Vec<MarkdownLinkRow> = b
                        .links
                        .into_iter()
                        .map(|l| MarkdownLinkRow {
                            label: l.label.into(),
                            url: l.url.into(),
                        })
                        .collect();
                    MarkdownBlockRow {
                        kind: b.kind.into(),
                        level: b.level as i32,
                        lang: b.lang.into(),
                        text: b.text.into(),
                        cells: ModelRc::new(VecModel::from(cells)),
                        links: ModelRc::new(VecModel::from(links)),
                    }
                })
                .collect();
            app.set_preview_md_blocks(ModelRc::new(VecModel::from(blocks)));
            app.set_preview_body_text("".into());
        }
        _ => {
            app.set_preview_has_image(false);
            app.set_preview_csv_headers(ModelRc::new(VecModel::from(Vec::<SharedString>::new())));
            app.set_preview_csv_rows(ModelRc::new(VecModel::from(
                Vec::<ModelRc<SharedString>>::new(),
            )));
            app.set_preview_md_blocks(ModelRc::new(VecModel::from(Vec::<MarkdownBlockRow>::new())));
            app.set_preview_body_text(session.content.as_str().into());
        }
    }
}
