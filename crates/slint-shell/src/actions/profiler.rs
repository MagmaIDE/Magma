//! Profiler Flamegraph & Code Coverage UI callbacks and sync.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{AppState, AppWindow, CoverageFileRow, HotspotRow, sync::refresh};

pub(crate) fn open(s: &mut AppState, tab: i32) {
    s.profiler_visible = true;
    s.profiler_tab = tab;
    s.profiler_note.clear();
    s.editor.frame_dirty = true;
}

pub(crate) fn sync(app: &AppWindow, s: &AppState) {
    app.set_profiler_visible(s.profiler_visible);
    app.set_profiler_tab(s.profiler_tab);
    app.set_profiler_note(s.profiler_note.as_str().into());

    if !s.editor.profiler.coverage.is_empty() {
        let (cov, tot, pct) = s.editor.profiler.coverage.overall_summary();
        app.set_status_coverage(format!("Cov: {pct:.1}%").into());
        app.set_profiler_coverage_header(
            format!("Overall Coverage: {cov}/{tot} lines ({pct:.1}%)").into(),
        );
    } else {
        app.set_status_coverage("".into());
        app.set_profiler_coverage_header("".into());
    }

    if !s.profiler_visible {
        return;
    }

    if let Some(prof) = &s.editor.profiler.last_profile {
        app.set_profiler_header(
            format!("{} — {} samples", prof.title, prof.total_samples).into(),
        );
        let rows: Vec<HotspotRow> = prof
            .top_hotspots(40)
            .into_iter()
            .map(|(name, samples, pct)| HotspotRow {
                name: name.into(),
                samples: samples as i32,
                percent_label: format!("{pct:5.1}%").into(),
                ratio: (pct / 100.0).clamp(0.0, 1.0) as f32,
            })
            .collect();
        app.set_profiler_hotspots(ModelRc::new(VecModel::from(rows)));
    } else {
        app.set_profiler_header("".into());
        app.set_profiler_hotspots(ModelRc::new(VecModel::from(Vec::<HotspotRow>::new())));
    }

    let mut files: Vec<_> = s.editor.profiler.coverage.files.values().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let cov_rows: Vec<CoverageFileRow> = files
        .into_iter()
        .map(|fc| {
            let (c, t, pct) = fc.summary();
            CoverageFileRow {
                path: fc.path.clone().into(),
                summary: format!("{pct:5.1}% ({c}/{t})").into(),
                ratio: (pct / 100.0).clamp(0.0, 1.0) as f32,
            }
        })
        .collect();
    app.set_profiler_coverage_files(ModelRc::new(VecModel::from(cov_rows)));
}

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_coverage_open(move || {
            let mut s = state.borrow_mut();
            open(&mut s, 1);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_profiler_load_profile(move || {
            let mut dialog = rfd::FileDialog::new();
            {
                let s = state.borrow();
                if let Some(root) = s.editor.project_manager.project.root.as_deref() {
                    dialog = dialog.set_directory(root);
                }
            }
            let Some(file) = dialog.pick_file() else {
                return;
            };
            let mut s = state.borrow_mut();
            let mut args = HashMap::new();
            args.insert(
                "path".to_string(),
                ArgValue::Path(file.to_string_lossy().into_owned()),
            );
            match execute_command(&mut s.editor, "profile-load", &args) {
                Ok(()) => s.profiler_note = "Profile loaded".into(),
                Err(e) => s.profiler_note = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_profiler_load_coverage(move || {
            let mut dialog = rfd::FileDialog::new();
            {
                let s = state.borrow();
                if let Some(root) = s.editor.project_manager.project.root.as_deref() {
                    dialog = dialog.set_directory(root);
                }
            }
            let Some(file) = dialog.pick_file() else {
                return;
            };
            let mut s = state.borrow_mut();
            let mut args = HashMap::new();
            args.insert(
                "path".to_string(),
                ArgValue::Path(file.to_string_lossy().into_owned()),
            );
            match execute_command(&mut s.editor, "coverage-load", &args) {
                Ok(()) => s.profiler_note = "Coverage loaded".into(),
                Err(e) => s.profiler_note = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_profiler_clear_coverage(move || {
            let mut s = state.borrow_mut();
            let _ = execute_command(&mut s.editor, "coverage-clear", &HashMap::new());
            s.profiler_note = "Coverage cleared".into();
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_profiler_close(move || {
            let mut s = state.borrow_mut();
            s.profiler_visible = false;
            refresh(&weak, &mut s);
        });
    }
}
