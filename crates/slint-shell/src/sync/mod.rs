//! The per-tick projection pass: editor state → Slint properties.
//!
//! `refresh` runs when the frame timer sees a dirty flag, a revision change,
//! or a resize.  Split across `agent` (agent dock + dialogs) and `overlays`
//! (hover/completion/quickfix/minimap) so each surface owns its sync.

mod agent;
mod build_tools;
mod containers;
mod containers_k8s;
mod db;
mod dock_panels;
mod geometry;
mod hover;
mod hover_spans;
mod overlays;
mod panel_registry;
pub(crate) mod preview;
mod render;
mod run_config;
pub(crate) mod scrollbar;
pub(crate) mod terminal;
mod tool_windows;
mod tree;

pub(crate) use geometry::{ModelGate, editor_grid, revision_of};

use std::time::Duration;

use kernel::render::frame::sync_viewport_scroll;
use slint::ComponentHandle;

use crate::actions::picker;
use crate::new_project;
use crate::pane;
use crate::{AppState, AppWindow, logical_size, projection, theme};

const STATUS_TTL: Duration = Duration::from_secs(6);

/// The milestone log fires on the first stabilized layout only; welcome
/// transitions re-arm the gate and would otherwise log a second "first".
static FIRST_FRAME_LOGGED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

pub(crate) fn refresh(weak: &slint::Weak<AppWindow>, state: &mut AppState) {
    let Some(app) = weak.upgrade() else { return };
    // Window geometry is noisy before the first real layout (stubs of 0,
    // 480, then the true size within three frames).  Chrome keeps syncing —
    // the window must never show an empty half-drawn shell — but the editor
    // surface waits for a stable size once the editor window itself is shown:
    // on Wayland a pre-created hidden window already reports its preferred
    // size, so advancing the gate while `launcher_visible` would mark the
    // viewport ready before the editor ever maps.
    let was_ready = state.window_ready;
    let viewport_ready = geometry::advance_window_ready(
        state.launcher_visible,
        &mut state.window_ready,
        &mut state.last_logical_width,
        logical_size(&app).0,
    );
    if !was_ready && viewport_ready && FIRST_FRAME_LOGGED.set(()).is_ok() {
        logging::info!(
            "milestone: first useful frame at {:?}",
            crate::boot_clock().elapsed()
        );
    }

    // `:vc` asks for the Version Control tool window; reveal it before the
    // chrome is synced so it appears in the same frame.
    if state.editor.vc.request_open {
        state.editor.vc.request_open = false;
        state.rail = 1;
    }
    // The Debug tool window exists only while a session does: when the last
    // session ends, put the rail back on the project tree.
    if state.rail == 2 && state.editor.debug.active_session().is_none() {
        state.rail = 0;
    }

    // Commands and chrome actions queue editor events (buffer-created drives
    // syntax highlighting and LSP attach); nothing else would drain them.
    state.editor.dispatch_events_scoped();

    // A picker source's answer arrives via the dispatch above; project it
    // while the overlay is open.
    if matches!(state.picker, crate::actions::picker::PickerKind::Source(_)) {
        picker::sync_source_items(weak, state);
    } else if matches!(
        state.picker,
        crate::actions::picker::PickerKind::SearchEverywhere(_)
    ) {
        picker::sync_search_everywhere_items(weak, state);
    }

    // Chord-bound `gui-*` commands ask for chrome surfaces here.
    if !state.editor.ui_requests.is_empty() {
        let requests = std::mem::take(&mut state.editor.ui_requests);
        for request in requests {
            if request == "database" {
                state.db_open = true;
                state.agent_open = false;
                state.build_open = false;
                state.containers_open = false;
                continue;
            }
            if request == "build-tools" {
                state.build_open = true;
                state.agent_open = false;
                state.db_open = false;
                state.containers_open = false;
                continue;
            }
            if request == "containers"
                || request == "containers:k8s"
                || request == "containers:toggle"
            {
                if request == "containers:toggle" {
                    state.containers_open = !state.containers_open;
                } else {
                    state.containers_open = true;
                    state.containers_tab = if request == "containers:k8s" { 1 } else { 0 };
                }
                if state.containers_open {
                    state.agent_open = false;
                    state.db_open = false;
                    state.build_open = false;
                    crate::actions::containers::trigger_initial_refresh(state);
                }
                continue;
            }
            if request == "terminal" {
                state.bottom = 0;
                continue;
            }
            if crate::actions::window::handle_request(state, &request) {
                continue;
            }
            if crate::actions::tree_ops::handle_request(weak, state, &request) {
                continue;
            }
            if !picker::handle_request(weak, state, &request) {
                logging::warn!("unhandled ui_request: {request}");
            }
        }
    }

    let ppx = app.window().scale_factor();
    let ppx = if ppx < 1.0 { 1.0 } else { ppx };
    let font_changed = state.editor.font_changed;
    if font_changed {
        state.editor.font_changed = false;
    }
    // Recompute the cell grid from the (possibly new) font metrics so the
    // editor and terminal stay tight instead of inheriting a fixed cell.
    if (font_changed || state.cell_w == 0)
        && let Some(bytes) = state.editor.font_config.primary_font()
    {
        let (cw, ch) = pane::measure_cell(bytes, state.editor.font_config.size);
        state.cell_w = cw.max(1);
        state.cell_h = ch.max(1);
        let (inset, beam) = pane::caret_metrics_fallback(bytes, state.editor.font_config.size);
        state.caret_inset = inset;
        state.caret_height = beam;
    }
    let atlas_rebuilt = font_changed || (ppx - state.atlas_ppx).abs() > 0.001;
    if atlas_rebuilt {
        if font_changed {
            state.editor.row_layouts.clear();
        }
        let chain = state.editor.font_config.font_chain();
        if !chain.is_empty() {
            state.atlas.rasterize_for_grid_with_fallbacks(
                &chain,
                state.editor.font_config.size,
                ppx,
                state.cell_w,
                state.cell_h,
            );
        }
        state.atlas_ppx = ppx;
        // The caret beam is the capital's ink span, measured from the
        // freshly rasterized pixels rather than trusted from font metrics,
        // which the device-scale rasterizer can quantize away from.
        if let Some((top, bottom)) = pane::atlas_ink_span_px(&state.atlas) {
            state.caret_inset = top as f32 / ppx;
            state.caret_height = (bottom - top + 1) as f32 / ppx;
        }
        // The grid did not change, but every glyph pixel did.
        state.surface_sig = 0;
        state.pane_row_sigs.clear();
        state.pane_rgba.clear();
        state.gutter_sig = 0;
    }

    sync_theme(&app, state);
    app.set_app_font_name(state.app_font_name.as_str().into());
    app.set_app_font_size(state.app_font_size);
    if let Some(w) = state.welcome.upgrade() {
        w.set_app_font_name(state.app_font_name.as_str().into());
        w.set_app_font_size(state.app_font_size);
    }
    if let Some(sw) = state.settings_win.upgrade() {
        sw.set_app_font_name(state.app_font_name.as_str().into());
        sw.set_app_font_size(state.app_font_size);
    }
    kernel::icons::sync_option(&mut state.editor);
    tree::sync_tree(&app, state);

    let ed = &mut state.editor;
    let (logical_w, _) = logical_size(&app);
    if viewport_ready {
        let (cols, rows) = editor_grid(&app, state.cell_w, state.cell_h);
        let resized = state.surface.width != cols as u16 || state.surface.height != rows as u16;
        if resized {
            state.surface.resize(cols as u16, rows as u16);
            ed.view_tree.resize(cols as u16, rows as u16);
            state.rendered_revision = u64::MAX;
            state.surface_sig = 0;
            state.pane_row_sigs.clear();
            state.pane_rgba.clear();
            state.gutter_sig = 0;
        }
        let rev_changed = state.rendered_revision != revision_of(ed);
        let scroll_before = ed
            .view_tree
            .focused_window()
            .and_then(|wid| ed.view_tree.window(wid))
            .map(|w| w.scroll_offset);
        sync_viewport_scroll(ed);
        let scroll_after = ed
            .view_tree
            .focused_window()
            .and_then(|wid| ed.view_tree.window(wid))
            .map(|w| w.scroll_offset);
        let scrolled = scroll_before != scroll_after;
        let force_full =
            resized || scrolled || (rev_changed && !ed.invalidation.needs_surface_repaint());
        // Caret and completion popup are native overlays (a grid-stamped
        // caret can only color whole cells); the kernel draws neither.
        render::render_and_sync_surface(&app, state, ppx, force_full);
    } else {
        // Hold the pane blank until the layout is honest — a surface sized
        // from stub geometry would paint only part of the view.
        app.set_pane(slint::Image::default());
        app.set_pane_width(0.0);
        app.set_pane_height(0.0);
        app.set_gutter_visible(false);
        app.set_gutter(slint::Image::default());
        state.surface_sig = 0;
        state.gutter_sig = 0;
        state.image_pane_key = 0;
        state.pane_row_sigs.clear();
    }
    tool_windows::sync_tabs(&app, state);
    tool_windows::sync_outline(&app, state);
    tool_windows::sync_refactor_preview(&app, state);
    dock_panels::sync(&app, state);
    let ed = &mut state.editor;

    app.set_active_rail(state.rail);
    app.set_sidebar_open(state.sidebar_open);
    let rail = state.rail.clamp(0, 2) as usize;
    app.set_sidebar_width(state.sidebar_widths[rail]);

    let crumbs: Vec<crate::BreadcrumbItem> = projection::breadcrumb_entries(ed)
        .into_iter()
        .map(|e| crate::BreadcrumbItem {
            label: e.label.into(),
            icon: e.icon.into(),
            is_symbol: e.is_symbol,
            clickable: e.clickable,
        })
        .collect();
    state.m_crumbs.set(crumbs, |m| app.set_breadcrumbs(m));

    let (file, modified) = projection::focused_file(ed);
    app.set_status_file(file.as_str().into());
    app.set_status_modified(modified);
    app.set_status_position(projection::cursor_position(ed).as_str().into());
    app.set_status_branch(projection::branch_label(ed).as_str().into());
    let (message, error) = projection::status_message(ed, &state.message, STATUS_TTL);
    app.set_status_message(message.as_str().into());
    app.set_status_error(error);
    // The async-open pipeline shows on the bottom progress strip; nothing
    // here invents progress the kernel is not reporting.
    state.m_progress.set(projection::progress_tasks(ed), |m| {
        app.set_progress_tasks(m)
    });
    {
        let cards = projection::notification_cards(ed);
        let model = std::rc::Rc::new(slint::VecModel::from(cards));
        app.set_notifications(slint::ModelRc::new(model));
    }
    {
        let segments: Vec<crate::StatusSegment> = ed
            .chrome.status_segments
            .iter()
            .map(|s| crate::StatusSegment {
                id: s.id.clone().into(),
                text: s.text.clone().into(),
                kind: s.kind.clone().into(),
            })
            .collect();
        let model = std::rc::Rc::new(slint::VecModel::from(segments));
        app.set_status_segments(slint::ModelRc::new(model));
    }
    let has_buffer = projection::focused_key(ed).is_some_and(|k| ed.buffers.get(k).is_some());
    app.set_editor_has_buffer(has_buffer);
    app.set_editor_loading(ed.project_manager.project.indexing || ed.chrome.session_restore_pending > 0);
    app.set_pane_message(projection::pane_message(ed).as_str().into());

    app.set_bottom_tool(state.bottom);
    app.set_bottom_terminal_count(ed.io.terminals.sessions.len() as i32);
    app.set_terminal_text(projection::terminal_text(ed).into());
    app.set_output_title(projection::output_title(ed).as_str().into());
    // The rows derive solely from `last_task`, so the kernel's generation
    // counter gates the rebuild; without it every keystroke re-parsed the
    // whole log.
    let task_gen = ed.last_task_generation;
    if state.output_cache.as_ref().map(|(g, _)| *g) != Some(task_gen) {
        let rows = projection::output_lines(ed);
        state.output_cache = Some((task_gen, rows.clone()));
        state.m_output_lines.set(rows, |m| app.set_output_lines(m));
        let summary = projection::output_summary(ed);
        app.set_output_outcome(summary.outcome.as_str().into());
        app.set_output_headline(summary.headline.as_str().into());
        app.set_output_summary(summary.summary.as_str().into());
        app.set_output_kind(summary.kind.as_str().into());
        state
            .m_output_runs
            .set(summary.runs, |m| app.set_output_runs(m));
        state
            .m_output_items
            .set(summary.items, |m| app.set_output_items(m));
    }
    let qf_epoch = ed.quickfix_epoch;
    if state.problems_cache.as_ref().map(|(g, _)| *g) != Some(qf_epoch) {
        let rows = projection::problem_rows(ed);
        state.problems_cache = Some((qf_epoch, rows.clone()));
        state.m_problems.set(rows, |m| app.set_problems(m));
    }
    let problems_count = state
        .problems_cache
        .as_ref()
        .map(|(_, rows)| rows.len())
        .unwrap_or(0);
    app.set_bottom_problems_count(problems_count as i32);
    app.set_dock_height(state.bottom_height);
    app.set_output_follow(state.output_follow);
    state.m_git_history.set(state.git_history.clone(), |m| {
        app.set_git_history(m);
    });
    app.set_status_mode(projection::status_mode(ed).as_str().into());
    // Recents feed the launcher window; the editor window has no use for
    // them since the welcome moved there.
    let welcome = state.welcome.upgrade();
    let home = std::env::var("HOME").ok();
    state.m_recents.set(
        projection::recent_projects(ed)
            .into_iter()
            .map(|path| {
                let (name, display) = projection::recents::split(&path, home.as_deref());
                crate::RecentProject {
                    name: name.into(),
                    display: display.into(),
                    path: path.into(),
                }
            })
            .collect::<Vec<crate::RecentProject>>(),
        |m| {
            if let Some(w) = &welcome {
                w.set_recents(m.clone());
            }
        },
    );
    // The launcher is its own small window: opening a project maps the
    // editor window at full size and closes the launcher, so no window is
    // ever resized and an open never flashes a partial-size app.  Show the
    // incoming window before hiding the outgoing one — the event loop quits
    // when the last window closes.
    let now_welcome = ed.project_manager.project.root.is_none() && !state.new_project.visible;
    if now_welcome != state.launcher_visible {
        state.launcher_visible = now_welcome;
        if let Some(w) = state.welcome.upgrade() {
            if now_welcome {
                crate::show_window(&w);
                logging::LogErr::log_err(app.hide());
            } else {
                // The editor window is (re)mapping: re-arm the stabilization
                // gate so the pane paints from its real size, never the
                // stub one it reported while hidden.
                state.window_ready = false;
                state.last_logical_width = 0.0;
                crate::show_window(&app);
                logging::LogErr::log_err(w.hide());
            }
        }
    }

    app.set_picker_visible(state.picker != picker::PickerKind::None);
    app.set_find_bar_visible(state.find_visible);
    app.set_find_bar_replace_visible(state.find_replace_visible);
    app.set_find_bar_match_text(state.find_match_text.as_str().into());
    app.set_find_bar_has_error(state.find_has_error);
    app.set_find_bar_regex(state.find_regex);
    app.set_find_bar_case_sensitive(state.find_case_sensitive);
    app.set_find_bar_whole_word(state.find_whole_word);
    crate::actions::remote::sync(&app, state);
    crate::actions::merge_rebase::sync(&app, state);
    crate::actions::profiler::sync(&app, state);
    app.set_context_menu_visible(state.context_menu.is_some());

    state.editor.chrome.file_conflicts.retain(|c| {
        state
            .editor
            .buffers
            .get(c.buf_key)
            .is_some_and(|arc| arc.lock().unwrap_or_else(|e| e.into_inner()).modified())
    });
    if let Some(conflict) = state.editor.chrome.file_conflicts.first() {
        app.set_file_conflict_visible(true);
        app.set_file_conflict_name(conflict.name.as_str().into());
        app.set_file_conflict_path(conflict.path.as_str().into());
    } else {
        app.set_file_conflict_visible(false);
    }
    tool_windows::sync_commit(&app, &mut state.editor, &state.message);
    panel_registry::default_panel_registry().sync_all(&app, state);

    app.set_menu_visible(state.menu_visible);
    app.set_menu_active(
        if state.menu_visible {
            state.menu_title.unwrap_or("")
        } else {
            ""
        }
        .into(),
    );
    app.set_menu_x(state.menu_x);
    let items = match state.menu_title {
        Some(title) => projection::menu_items(title),
        None => Vec::new(),
    };
    state.m_menu.set(items, |m| app.set_menu_items(m));
    if viewport_ready {
        terminal::sync(&app, state, logical_w, ppx, state.bottom_height);
        overlays::sync(&app, state);
    }

    state.rendered_revision = revision_of(&state.editor);
    // Input callbacks refresh synchronously; without this the frame timer
    // would run the whole pipeline a second time ≤20 ms later.
    state.editor.frame_dirty = false;
}

/// Commit tool window: repository identity, grouped changes, busy and error
/// surfaces — all read from the live VC state, never from UI-local mirrors.
fn sync_theme(app: &AppWindow, state: &mut AppState) {
    let name = state
        .editor
        .options
        .get("gui-theme")
        .cloned()
        .unwrap_or_else(|| "magma-dark".into());
    // The registry epoch joins the cache key: enabling, disabling, or
    // reloading a theme plugin changes what the same name resolves to.
    if state.theme_name == name && state.theme_epoch == state.editor.themes.epoch {
        return;
    }
    let palette = theme::palette(&state.editor, &name);
    theme::apply_slint(app, &palette, &state.editor.font_config.family);
    if let Some(w) = state.welcome.upgrade() {
        theme::apply_launcher(&w, &palette, &state.editor.font_config.family);
    }
    if let Some(sw) = state.settings_win.upgrade() {
        theme::apply_settings(&sw, &palette, &state.editor.font_config.family);
    }
    theme::apply_editor(&mut state.editor, &palette);
    state.theme_name = name;
    state.theme_epoch = state.editor.themes.epoch;
    state.surface_sig = 0;
    state.gutter_sig = 0;
    state.minimap_sig = 0;
    state
        .editor
        .invalidation
        .mark(kernel::render::damage::DirtyMask::ALL);
}
