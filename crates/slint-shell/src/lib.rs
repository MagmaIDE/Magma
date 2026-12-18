//! Slint frontend — a declarative shell over the kernel's `Surface` pipeline.
//!
//! The UI is split into reusable components (`ui/components/`) over a single
//! `Theme` global.  This file owns the event loop and the action boundary:
//! components emit commands, the shell applies them through the same registry
//! every other frontend uses.

mod actions;
mod app_state;
mod context;
mod dock_icon;
pub mod icons;
mod input;
mod lifecycle;
mod new_project;
mod offers;
mod palettes;
pub mod pane;
mod projection;
mod sync;
mod theme;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use kernel::boot::{self, BootOptions};
use kernel::render::gpu_atlas::GpuGlyphAtlas;
use kernel::render::surface::Surface;
use kernel::runtime::process_background_event;
use kernel::workspace::{self, WorkspaceRuntime};

use crate::actions::picker;
pub(crate) use crate::app_state::{AppState, system_prefers_dark};
#[cfg(feature = "janet")]
slint::include_modules!();

/// What the process was asked to open, already resolved by the CLI layer.
#[derive(Debug, Default)]
pub struct StartOptions {
    pub project: Option<std::path::PathBuf>,
    pub files: Vec<(std::path::PathBuf, Option<usize>)>,
    pub reopen_last: bool,
}

pub fn run(start: StartOptions) -> Result<(), Box<dyn std::error::Error>> {
    let _ = boot_clock();
    let wgpu_selected = slint::BackendSelector::new()
        .require_wgpu_30(slint::wgpu_30::WGPUConfiguration::Automatic(
            slint::wgpu_30::WGPUSettings::default(),
        ))
        .select();
    if let Err(err) = wgpu_selected {
        logging::warn!(
            "wgpu_30 backend unavailable ({err}); falling back to default Slint backend"
        );
        slint::BackendSelector::new().select()?;
    }
    dock_icon::apply_logo();
    // Register the bundled Symbols Nerd Font so icon-pack glyphs render,
    // and JetBrains Mono so `Theme.font-mono` always names a real family
    // (the editor's font aliases mean nothing to the UI text stack).
    {
        use slint::fontique_011::fontique;
        let faces: [&[u8]; 3] = [
            include_bytes!("../../../assets/fonts/SymbolsNerdFont-Regular.ttf"),
            include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"),
            include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf"),
        ];
        let mut collection = slint::fontique_011::shared_collection();
        for bytes in faces {
            let blob = fontique::Blob::new(std::sync::Arc::new(bytes.to_vec()));
            let _ = collection.register_fonts(blob, None);
        }
    }
    #[cfg(feature = "janet")]
    let rt = {
        let r = scripting::JanetRuntime::new();
        Some(Box::new(r) as Box<dyn kernel::script_runtime::ScriptRuntime>)
    };
    #[cfg(not(feature = "janet"))]
    let rt = None;

    let boot = boot::bootstrap(
        BootOptions {
            interactive: true,
            reopen_last_project: start.reopen_last,
        },
        rt,
    )?;
    logging::info!(
        "milestone: editor bootstrapped at {:?}",
        boot_clock().elapsed()
    );

    let mut editor = boot.editor;
    if editor.font_config.loaded_fonts.is_empty() {
        editor.font_config.bootstrap_default_font();
    } else if editor.font_config.fallback.is_empty() {
        editor.font_config.load_system_fallbacks();
    }
    // Follow the OS appearance for the first launch; a persisted choice
    // (Settings › Theme) always wins over the system default.
    if !editor.options.contains_key("gui-theme") {
        let dark = system_prefers_dark();
        editor.options.insert(
            "gui-theme".into(),
            if dark {
                "magma-dark".into()
            } else {
                "magma-light".into()
            },
        );
    }
    if editor.buffers.is_empty() {
        let key = editor.create_buffer("*scratch*");
        if let Some(win) = editor.view_tree.focused_window_mut() {
            win.buffer_id = Some(key);
        }
    }
    let atlas = GpuGlyphAtlas::new();
    let gpu_renderer = Rc::new(RefCell::new(None));
    let (init_cell_w, init_cell_h, init_caret_inset, init_caret_height) = editor
        .font_config
        .primary_font()
        .map(|b| {
            let (w, h) = pane::measure_cell(b, editor.font_config.size);
            let (inset, beam) = pane::caret_metrics_fallback(b, editor.font_config.size);
            (w, h, inset, beam)
        })
        .unwrap_or((7, 17, 0.0, 17.0));

    let workspace = WorkspaceRuntime::new(&editor);
    let state = Rc::new(RefCell::new(AppState {
        editor,
        bg_receiver: boot.bg_receiver,
        atlas,
        atlas_ppx: 0.0,
        gpu_renderer: Rc::clone(&gpu_renderer),
        cell_w: init_cell_w,
        cell_h: init_cell_h,
        caret_inset: init_caret_inset,
        caret_height: init_caret_height,
        caret_blink_on: true,
        caret_blink_last: std::time::Instant::now(),
        surface: Surface::new(1, 1),
        terminal_grid: (0, 0, 0),
        surface_sig: 0,
        pane_row_sigs: Vec::new(),
        pane_rgba: Vec::new(),
        pane_px_size: (0, 0),
        gutter_sig: 0,
        image_pane_key: 0,
        rendered_revision: u64::MAX,
        refresh_scheduled: false,
        message: String::new(),
        workspace,
        tree_nodes: Vec::new(),
        dirs: HashSet::new(),
        expanded: HashSet::new(),
        tree_epoch: u64::MAX,
        tree_root: None,
        tree_filter: String::new(),
        tree_filter_active: false,
        tree_compact_middle: true,
        tree_auto_select: false,
        tree_last_selected_path: String::new(),
        tree_selected: String::new(),
        tree_selected_set: HashSet::new(),
        tree_selection_anchor: String::new(),
        tree_visible_paths: Vec::new(),
        tree_inline_edit: None,
        tree_rename_text: String::new(),
        delete_confirm: None,
        rail: 0,
        project_view_mode: 0,
        outline_collapsed: HashSet::new(),
        outline_filter: String::new(),
        outline_filter_active: false,
        outline_sort_alpha: false,
        outline_last_buf: None,
        sidebar_open: true,
        active_dock_panels: [None, None, None],
        bottom_height: 240.0,
        output_follow: true,
        output_cache: None,
        problems_cache: None,
        sidebar_widths: [240.0, 300.0, 420.0],
        db_open: false,
        build_open: false,
        build_collapsed: HashSet::new(),
        containers_open: false,
        containers_tab: 0,
        containers_project_only: false,
        containers_filter: String::new(),
        containers_filter_active: false,
        containers_selected_key: String::new(),
        containers_collapsed: HashSet::new(),
        db_col_widths: HashMap::new(),
        db_tree_filter: String::new(),
        db_tree_filter_active: false,
        db_dialog: None,
        run_config_dialog: None,
        debug_expanded: HashSet::new(),
        debug_scope_seen: None,
        debug_ref_slots: Vec::new(),
        window_ready: false,
        last_logical_width: 0.0,
        welcome: slint::Weak::default(),
        settings_win: slint::Weak::default(),
        launcher_visible: false,
        theme_name: String::new(),
        theme_epoch: 0,
        app_font_name: String::new(),
        app_font_size: 12.0,
        menu_title: None,
        menu_x: 0.0,
        menu_visible: false,
        bottom: -1,
        agent_open: false,
        agent_active: None,
        agent_mode: kernel::agent::AgentMode::Agent,
        agent_session_search: String::new(),
        agent_sessions_loaded_root: None,
        agent_expanded: HashSet::new(),
        agent_dock_width: 380.0,
        agent_attachments: Vec::new(),
        agent_model_search: String::new(),
        agent_manage_open: false,
        last_px: 0.0,
        last_py: 0.0,
        hovering: false,
        hover_none_since: None,
        hover_seen: None,
        picker: picker::PickerKind::None,
        picker_query: String::new(),
        picker_selected: 0,
        picker_items: Vec::new(),
        visible_items: Vec::new(),
        se_text_epoch: 0,
        find_visible: false,
        find_replace_visible: false,
        find_regex: false,
        find_case_sensitive: false,
        find_whole_word: false,
        remote_visible: false,
        remote_note: String::new(),
        merge_rebase_visible: false,
        merge_rebase_tab: 0,
        merge_rebase_note: String::new(),
        rebase_plan: kernel::vcs::rebase::RebasePlan::default(),
        profiler_visible: false,
        profiler_tab: 0,
        profiler_note: String::new(),
        find_query: String::new(),
        find_replacement: String::new(),
        find_match_text: String::new(),
        find_has_error: false,
        context_menu: None,
        context_path: String::new(),
        quit_confirm_visible: false,
        new_project: new_project::NewProjectState::default(),
        quit_when_clean: false,
        settings_visible: false,
        gallery_visible: false,
        settings_category: 0,
        settings_search: String::new(),
        plugin_filter: String::new(),
        plugin_category_filter: "all".into(),
        plugin_marketplace_epoch: 0,
        settings_rows_dirty: false,
        terminal_scroll: 0,
        git_history: Vec::new(),
        wheel_y: 0.0,
        wheel_x: 0.0,
        double_shift: input::DoubleShiftDetector::default(),
        minimap_sig: 0,
        terminal_sig: 0,
        m_tabs: sync::ModelGate::new(),
        m_tree: sync::ModelGate::new(),
        m_crumbs: sync::ModelGate::new(),
        m_output_lines: sync::ModelGate::new(),
        m_output_runs: sync::ModelGate::new(),
        m_output_items: sync::ModelGate::new(),
        m_problems: sync::ModelGate::new(),
        m_progress: sync::ModelGate::new(),
        m_recents: sync::ModelGate::new(),
        m_sessions: sync::ModelGate::new(),
        m_git_history: sync::ModelGate::new(),
        m_menu: sync::ModelGate::new(),
        m_new_project_templates: sync::ModelGate::new(),
        m_new_project_languages: sync::ModelGate::new(),
        m_hover_lines: sync::ModelGate::new(),
        m_completion_entries: sync::ModelGate::new(),
        m_quickfix_items: sync::ModelGate::new(),
        m_db_sources: sync::ModelGate::new(),
        m_db_tree: sync::ModelGate::new(),
        m_db_columns: sync::ModelGate::new(),
        m_build_rows: sync::ModelGate::new(),
        m_containers_rows: sync::ModelGate::new(),
        m_toolbar_run_configs: sync::ModelGate::new(),
        m_rc_items: sync::ModelGate::new(),
        m_rc_options: sync::ModelGate::new(),
        m_rc_before: sync::ModelGate::new(),
        m_rc_toolchains: sync::ModelGate::new(),
        m_rc_toolchain_values: sync::ModelGate::new(),
        db_rows_cache: Vec::new(),
    }));

    let app = AppWindow::new()?;
    app.set_has_native_menu_bar(cfg!(any(target_os = "macos", target_os = "windows")));
    {
        let gpu_slot = Rc::clone(&gpu_renderer);
        if let Err(err) = app.window().set_rendering_notifier(move |rendering_state, graphics_api| {
            match rendering_state {
                slint::RenderingState::RenderingSetup => {
                    if let slint::GraphicsAPI::WGPU30 { device, queue, .. } = graphics_api {
                        *gpu_slot.borrow_mut() =
                            Some(crate::pane::wgpu_renderer::WgpuSurfaceRenderer::new(
                                device.clone(),
                                queue.clone(),
                            ));
                        logging::info!("live WGPU 30 surface renderer initialized");
                    }
                }
                slint::RenderingState::RenderingTeardown => {
                    *gpu_slot.borrow_mut() = None;
                }
                _ => {}
            }
        }) {
            logging::warn!("rendering notifier unavailable: {err:?}");
        }
    }
    let welcome = WelcomeWindow::new()?;
    let settings_win = SettingsWindow::new()?;
    logging::info!("milestone: window created at {:?}", boot_clock().elapsed());

    icons::install(&app);
    icons::install_welcome(&welcome);
    icons::install_settings(&settings_win);

    {
        let mut s = state.borrow_mut();
        s.welcome = welcome.as_weak();
        s.settings_win = settings_win.as_weak();
    }

    actions::install(&app, Rc::clone(&state));
    actions::settings::install_window(&app, &settings_win, Rc::clone(&state));
    lifecycle::install(&app, Rc::clone(&state));

    // The launcher routes into the same actions as the editor menus, then
    // refreshes the editor projection so the new project's first frame is
    // already projected when its window maps.
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        welcome.on_new_project(move || {
            let mut s = state.borrow_mut();
            new_project::open(&weak, &mut s);
            s.editor.frame_dirty = true;
            sync::refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        welcome.on_open_folder(move || {
            let mut s = state.borrow_mut();
            actions::open_project_dialog(&mut s);
            s.editor.frame_dirty = true;
            sync::refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        welcome.on_open_recent(move |path| {
            let mut s = state.borrow_mut();
            actions::open_project_path(&mut s, &path);
            s.editor.frame_dirty = true;
            sync::refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        welcome.on_open_settings(move || {
            let mut s = state.borrow_mut();
            actions::settings::open(&weak, &mut s, 0);
            s.editor.frame_dirty = true;
            sync::refresh(&weak, &mut s);
        });
    }

    // Persisted font choices go on before the first refresh so the first
    // frame already renders with them.
    {
        let mut s = state.borrow_mut();
        actions::fonts::restore_persisted_fonts(&app.as_weak(), &mut s);
    }

    // The project opens only after the window exists.  `open-project` now
    // establishes context synchronously and pushes the walk, session
    // restore, and task detection onto the pool, so nothing here can stall
    // the first frame.
    let startup_project = start
        .project
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .or(boot.reopen_project);
    if let Some(path) = startup_project {
        let mut args = HashMap::new();
        args.insert(
            "path".to_string(),
            kernel::command::args::ArgValue::Path(path),
        );
        if !start.files.is_empty() {
            args.insert(
                "restore-session".to_string(),
                kernel::command::args::ArgValue::Boolean(false),
            );
        }
        let mut s = state.borrow_mut();
        match kernel::command::execute_command(&mut s.editor, "open-project", &args) {
            Err(e) => logging::warn!("Could not open project: {e}"),
            Ok(()) => {
                for (file, line) in &start.files {
                    let mut args = HashMap::new();
                    args.insert(
                        "path".to_string(),
                        kernel::command::args::ArgValue::Path(file.to_string_lossy().into_owned()),
                    );
                    if let Err(e) =
                        kernel::command::execute_command(&mut s.editor, "open-file", &args)
                    {
                        logging::warn!("Could not open {}: {e}", file.display());
                        continue;
                    }
                    if let Some(line) = line {
                        let mut args = HashMap::new();
                        args.insert(
                            "line".to_string(),
                            kernel::command::args::ArgValue::Integer(*line as i64),
                        );
                        let _ = kernel::command::execute_command(&mut s.editor, "goto-line", &args);
                    }
                }
            }
        }
    }

    // One of the two windows is always up: the launcher while no project is
    // open, the editor otherwise.  Opening a project maps the editor window
    // at full size and closes the launcher — no window is ever resized, so
    // an open never flashes a partial-size app.
    let _window_guard = actions::window::register_current_window();
    let launcher = {
        let mut s = state.borrow_mut();
        s.launcher_visible = s.editor.project_manager.project.root.is_none();
        s.launcher_visible
    };
    if launcher {
        show_window(&welcome);
    } else {
        show_window(&app);
    }

    sync::refresh(&app.as_weak(), &mut state.borrow_mut());

    let timer = slint::Timer::default();
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(16),
            move || {
                let Ok(mut s) = state.try_borrow_mut() else {
                    return;
                };
                let s = &mut *s;
                // `quit`/`force-quit`/`save-and-quit` only set the flag — the
                // persist that the window-close path gets must happen here too.
                if !s.editor.running {
                    workspace::persist_session(&s.editor);
                    workspace::close_editor_session(&mut s.editor);
                    logging::LogErr::log_err(slint::quit_event_loop());
                    return;
                }
                // A refused `quit` (dirty buffers) raises the confirmation
                // dialog instead of dying on the status-bar error alone.
                if s.editor.quit_refused {
                    s.editor.quit_refused = false;
                    if !s.editor.dirty_buffer_names().is_empty() {
                        lifecycle::show_confirm(&weak, s);
                        return;
                    }
                }
                // "Save All" in the dialog: quit once the async writes land.
                if s.quit_when_clean && s.editor.dirty_buffer_names().is_empty() {
                    s.quit_when_clean = false;
                    s.quit_confirm_visible = false;
                    let _ =
                        kernel::command::execute_command(&mut s.editor, "quit", &HashMap::new());
                }
                s.workspace.maintain(&mut s.editor);
                // Budgeted drain: a burst of loaded session buffers or walk
                // batches must not turn one tick into a long callback — the
                // rest continue next tick.
                let drain_deadline = std::time::Instant::now() + Duration::from_millis(4);
                let mut bg_events_processed = 0usize;
                #[cfg(feature = "janet")]
                let _editor_scope = scripting::EditorScope::new(&mut s.editor);
                while let Ok(event) = s.bg_receiver.try_recv() {
                    process_background_event(&mut s.editor, event);
                    bg_events_processed += 1;
                    if std::time::Instant::now() >= drain_deadline {
                        break;
                    }
                }
                #[cfg(feature = "janet")]
                drop(_editor_scope);
                // Caret blink: reset to visible on any mutation, otherwise
                // toggle the phase every ~400 ms so the caret blinks while idle.
                let now = std::time::Instant::now();
                let focused = s.editor.view_tree.focused_window().is_some();
                if s.editor.frame_dirty {
                    s.caret_blink_on = true;
                    s.caret_blink_last = now;
                }
                let mut blink_changed = false;
                if focused && now.duration_since(s.caret_blink_last) >= Duration::from_millis(400) {
                    s.caret_blink_on = !s.caret_blink_on;
                    s.caret_blink_last = now;
                    blink_changed = true;
                }
                let resized = !s.launcher_visible
                    && weak.upgrade().is_some_and(|app| {
                        // The window is unmapped during the first refresh, so its
                        // scale factor only becomes final once the backend shows it.
                        let ppx = app.window().scale_factor();
                        if (ppx - s.atlas_ppx).abs() > 0.001 {
                            return true;
                        }
                        let (cols, rows) = sync::editor_grid(&app, s.cell_w, s.cell_h);
                        s.surface.width != cols as u16 || s.surface.height != rows as u16
                    });
                if resized
                    || (!s.launcher_visible && !s.window_ready)
                    || s.editor.frame_dirty
                    || blink_changed
                    || (bg_events_processed > 0
                        && s.rendered_revision != sync::revision_of(&s.editor))
                {
                    s.editor.frame_dirty = false;
                    s.refresh_scheduled = false;
                    sync::refresh(&weak, s);
                }
            },
        );
    }
    // The dock tile is only created once the app finishes launching, so the
    // icon set before the loop starts is dropped — re-apply from inside it.
    slint::Timer::single_shot(Duration::from_millis(100), dock_icon::apply_logo);
    slint::run_event_loop()?;
    drop(timer);
    {
        let mut s = state.borrow_mut();
        workspace::persist_session(&s.editor);
        workspace::close_editor_session(&mut s.editor);
    }
    drop(state);
    boot::shutdown(boot.runtime);
    Ok(())
}

/// Process-start anchor for startup-milestone timing logs.
fn boot_clock() -> std::time::Instant {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *START.get_or_init(std::time::Instant::now)
}

/// Show a Slint window and explicitly request an initial redraw.
///
/// On Wayland, `i-slint-backend-winit` pre-creates hidden `xdg_toplevel` surfaces
/// during `resumed` and drops their initial `RedrawRequested` while `Hidden`.
/// Later `show()` skips pre-rendering on Wayland and `winit::Window::set_visible`
/// is a no-op there; until the first draw populates Slint's `redraw_tracker`,
/// property mutations do not schedule redraws either, so without an explicit
/// `request_redraw()` no buffer is ever committed and the compositor never maps
/// the window.
pub(crate) fn show_window<C: slint::ComponentHandle>(component: &C) {
    logging::LogErr::log_err(component.show());
    component.window().request_redraw();
}

fn logical_size(app: &AppWindow) -> (f32, f32) {
    let size = app.window().size();
    let scale = app.window().scale_factor().max(1.0);
    (size.width as f32 / scale, size.height as f32 / scale)
}
