//! The shell's per-window state: everything the projection pass reads and
//! the action callbacks mutate, one `RefCell` away from every callback.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use kernel::project::tree::FileNode;
use kernel::render::gpu_atlas::GpuGlyphAtlas;
use kernel::render::surface::Surface;
use kernel::runtime::BackgroundEvent;
use kernel::state::Editor;
use kernel::workspace::WorkspaceRuntime;

use crate::actions::{picker, run_config};
use crate::context;
use crate::sync;
use crate::{
    BuildToolRow, CompletionEntry, ContainerRow, DbCell, DbGridColumn, DbTreeRow, GitHistoryRow,
    HoverLine, LanguageItem, MenuItem, OutputLine, ProblemRow, ProgressTask, TabItem,
    TaskResultRow, TaskRunTab, TemplateItem, TreeItem, WelcomeWindow,
};

use crate::new_project;

/// One context attachment staged in the agent composer.
pub(crate) struct AgentAttachment {
    pub(crate) label: String,
    pub(crate) body: String,
}

/// The data-source dialog's working form.  `editing` targets an existing
/// source for updates; `None` creates one.
pub(crate) struct DbDialog {
    pub(crate) editing: Option<u64>,
    pub(crate) kind_index: usize,
    pub(crate) name: String,
    pub(crate) host: String,
    pub(crate) port: String,
    pub(crate) database: String,
    pub(crate) user: String,
    pub(crate) password: String,
    pub(crate) save_password: bool,
    pub(crate) ssl_index: usize,
    pub(crate) trust_cert: bool,
    pub(crate) url_mode: bool,
    pub(crate) url: String,
    pub(crate) testing: bool,
    /// Whether the UI form still needs to be populated from state.
    pub(crate) needs_hydration: bool,
    /// Whether the port field should be pushed from state (e.g. after a
    /// kind change resets it to the driver default).
    pub(crate) port_push: bool,
    /// The probe this dialog is waiting on; stale results drop.
    pub(crate) test_token: u64,
}

pub(crate) struct AppState {
    pub(crate) editor: Editor,
    pub(crate) bg_receiver: tokio::sync::mpsc::UnboundedReceiver<BackgroundEvent>,
    pub(crate) atlas: GpuGlyphAtlas,
    pub(crate) atlas_ppx: f32,
    pub(crate) gpu_renderer:
        std::rc::Rc<std::cell::RefCell<Option<crate::pane::wgpu_renderer::WgpuSurfaceRenderer>>>,
    pub(crate) cell_w: u32,
    pub(crate) cell_h: u32,
    /// Empty leading above the glyphs in a row; the caret starts below it.
    pub(crate) caret_inset: f32,
    /// Beam height in logical px: cap line to baseline, measured from the
    /// atlas like `caret_inset` so the beam ends where the ink ends.
    pub(crate) caret_height: f32,
    /// Whether the caret is currently in its visible blink phase.
    pub(crate) caret_blink_on: bool,
    /// Instant of the last blink phase transition (or activity reset).
    pub(crate) caret_blink_last: std::time::Instant,
    pub(crate) surface: Surface,
    pub(crate) terminal_grid: (usize, u32, u32),
    pub(crate) surface_sig: u64,
    pub(crate) pane_row_sigs: Vec<u64>,
    pub(crate) pane_rgba: Vec<u8>,
    pub(crate) pane_px_size: (u32, u32),
    pub(crate) gutter_sig: u64,
    pub(crate) image_pane_key: u64,
    pub(crate) rendered_revision: u64,
    /// True while a coalesced next-turn `refresh()` is already queued.
    pub(crate) refresh_scheduled: bool,
    pub(crate) message: String,
    pub(crate) workspace: WorkspaceRuntime,
    pub(crate) tree_nodes: Vec<FileNode>,
    pub(crate) dirs: HashSet<String>,
    pub(crate) expanded: HashSet<String>,
    pub(crate) tree_epoch: u64,
    pub(crate) tree_root: Option<PathBuf>,
    pub(crate) tree_filter: String,
    pub(crate) tree_filter_active: bool,
    pub(crate) tree_compact_middle: bool,
    pub(crate) tree_auto_select: bool,
    pub(crate) tree_last_selected_path: String,
    pub(crate) tree_selected: String,
    pub(crate) tree_selected_set: HashSet<String>,
    pub(crate) tree_selection_anchor: String,
    pub(crate) tree_visible_paths: Vec<String>,
    pub(crate) tree_inline_edit: Option<crate::actions::tree_ops::TreeInlineMode>,
    pub(crate) tree_rename_text: String,
    pub(crate) delete_confirm: Option<crate::actions::tree_ops::DeleteConfirmState>,
    pub(crate) rail: i32,
    pub(crate) project_view_mode: i32,
    pub(crate) outline_collapsed: HashSet<String>,
    pub(crate) outline_filter: String,
    pub(crate) outline_filter_active: bool,
    pub(crate) outline_sort_alpha: bool,
    pub(crate) outline_last_buf: Option<usize>,
    pub(crate) sidebar_open: bool,
    /// Active generic dock panel IDs per side: [Left, Right, Bottom].
    pub(crate) active_dock_panels: [Option<String>; 3],
    /// Bottom dock height; the top-edge drag handle edits it.
    pub(crate) bottom_height: f32,
    /// Output pane follows the newest lines as they land.
    pub(crate) output_follow: bool,
    /// Row projection of `last_task`, rebuilt only when the kernel bumps
    /// `last_task_generation` — never per keystroke.
    pub(crate) output_cache: Option<(u64, Vec<OutputLine>)>,
    /// Problem-panel rows, rebuilt only when `quickfix_epoch` changes.
    pub(crate) problems_cache: Option<(u64, Vec<ProblemRow>)>,
    /// Per-tool dock widths (project, commit, debug); the drag handle edits
    /// the active one.
    pub(crate) sidebar_widths: [f32; 3],
    /// DAP variablesReferences the user opened in the variables tree.
    /// The Database tool window on the right, beneath the Agent dock.
    pub(crate) db_open: bool,
    /// The Build Tools right dock and the set of collapsed toolchain ids.
    pub(crate) build_open: bool,
    pub(crate) build_collapsed: HashSet<String>,
    /// The Containers (Docker & Kubernetes) right dock state.
    pub(crate) containers_open: bool,
    pub(crate) containers_tab: i32,
    pub(crate) containers_project_only: bool,
    pub(crate) containers_filter: String,
    pub(crate) containers_filter_active: bool,
    pub(crate) containers_selected_key: String,
    pub(crate) containers_collapsed: HashSet<String>,
    /// Per-tab grid column widths, the drag handle edits the active tab's.
    pub(crate) db_col_widths: HashMap<u64, Vec<f32>>,
    /// Explorer object-name filter (live, projection-side).
    pub(crate) db_tree_filter: String,
    pub(crate) db_tree_filter_active: bool,
    /// The open data-source dialog (None while closed).
    pub(crate) db_dialog: Option<DbDialog>,
    /// The open Run Configurations dialog (None while closed).
    pub(crate) run_config_dialog: Option<run_config::RunConfigDialog>,
    pub(crate) debug_expanded: HashSet<i64>,
    /// The scope reference those expansions belong to; a new stop resets.
    pub(crate) debug_scope_seen: Option<i64>,
    /// Slot table from the last debug sync: UI row ids → DAP ids.
    pub(crate) debug_ref_slots: Vec<i64>,
    /// Chrome syncs from the first frame; only the editor surface waits for
    /// the window's real size — the pre-map stub sizes would otherwise
    /// derive a viewport scroll that never unwinds.
    pub(crate) window_ready: bool,
    pub(crate) last_logical_width: f32,
    /// The launcher window; visible exactly while no project is open.
    pub(crate) welcome: slint::Weak<WelcomeWindow>,
    /// The standalone settings window; opens independently from Welcome or Editor.
    pub(crate) settings_win: slint::Weak<crate::SettingsWindow>,
    pub(crate) launcher_visible: bool,
    pub(crate) theme_name: String,
    /// The theme registry epoch the applied `theme_name` came from; a
    /// plugin reload or unload bumps it and forces a re-apply.
    pub(crate) theme_epoch: u64,
    pub(crate) app_font_name: String,
    pub(crate) app_font_size: f32,
    pub(crate) menu_title: Option<&'static str>,
    pub(crate) menu_x: f32,
    pub(crate) menu_visible: bool,
    pub(crate) bottom: i32,
    pub(crate) agent_open: bool,
    /// Pinned session for the agent dock; `None` follows the newest.
    pub(crate) agent_active: Option<u64>,
    /// Active interaction mode (Ask / Plan / Agent) for the composer.
    pub(crate) agent_mode: kernel::agent::AgentMode,
    /// Filter text inside the session history popover.
    pub(crate) agent_session_search: String,
    /// Project root whose persisted sessions have already been loaded.
    pub(crate) agent_sessions_loaded_root: Option<PathBuf>,
    /// Transcript entries the user folded open, keyed by (session, index).
    pub(crate) agent_expanded: HashSet<(u64, usize)>,
    pub(crate) agent_dock_width: f32,
    /// Context attachments staged in the composer (label + body).
    pub(crate) agent_attachments: Vec<AgentAttachment>,
    pub(crate) agent_model_search: String,
    /// The provider-management overlay is open over a live conversation.
    pub(crate) agent_manage_open: bool,
    pub(crate) last_px: f32,
    pub(crate) last_py: f32,
    pub(crate) hovering: bool,
    pub(crate) hover_none_since: Option<std::time::Instant>,
    /// Last card shown (word, buffer, when) — a re-entered word re-shows
    /// its card instantly instead of re-paying the dwell.
    pub(crate) hover_seen: Option<(String, usize, std::time::Instant)>,
    /// The active picker surface (Go to File/Symbol, buffers, palette,
    /// prompts).  `None` while hidden.
    pub(crate) picker: picker::PickerKind,
    pub(crate) picker_query: String,
    pub(crate) picker_selected: usize,
    /// The full (unfiltered) picker entries: title, detail, meta, payload.
    pub(crate) picker_items: Vec<picker::PickerItem>,
    /// Indices into `picker_items` the visible rows show, in row order.
    pub(crate) visible_items: Vec<usize>,
    /// Last applied async Search Everywhere text results epoch.
    pub(crate) se_text_epoch: u64,
    /// Find bar state: mode, and the match readout text.
    pub(crate) find_visible: bool,
    pub(crate) find_replace_visible: bool,
    /// The find bar's `.*` toggle: search and replace compile as regex.
    pub(crate) find_regex: bool,
    pub(crate) find_case_sensitive: bool,
    pub(crate) find_whole_word: bool,
    pub(crate) remote_visible: bool,
    pub(crate) remote_note: String,
    pub(crate) merge_rebase_visible: bool,
    pub(crate) merge_rebase_tab: i32,
    pub(crate) merge_rebase_note: String,
    pub(crate) rebase_plan: kernel::vcs::rebase::RebasePlan,
    pub(crate) profiler_visible: bool,
    pub(crate) profiler_tab: i32,
    pub(crate) profiler_note: String,
    pub(crate) find_query: String,
    pub(crate) find_replacement: String,
    pub(crate) find_match_text: String,
    pub(crate) find_has_error: bool,
    /// The open context menu and the object it targets (tab index or tree
    /// path), so its commands know what to act on.
    pub(crate) context_menu: Option<context::ContextTarget>,
    /// The path a tree context menu was raised on.
    pub(crate) context_path: String,
    /// The unsaved-changes dialog raised over a refused quit.
    pub(crate) quit_confirm_visible: bool,
    /// New Project wizard overlay state.
    pub(crate) new_project: new_project::NewProjectState,
    /// Save was chosen in that dialog; quit once the dirty set drains
    /// (async writes keep buffers dirty until the write-confirmed events
    /// land).
    pub(crate) quit_when_clean: bool,
    pub(crate) settings_visible: bool,
    pub(crate) gallery_visible: bool,
    pub(crate) settings_category: i32,
    pub(crate) settings_search: String,
    pub(crate) plugin_filter: String,
    pub(crate) plugin_category_filter: String,
    pub(crate) plugin_marketplace_epoch: u64,
    /// Options/page changed and the settings rows need re-projection.
    pub(crate) settings_rows_dirty: bool,
    pub(crate) terminal_scroll: usize,
    pub(crate) git_history: Vec<GitHistoryRow>,
    pub(crate) wheel_y: f32,
    pub(crate) wheel_x: f32,
    pub(crate) double_shift: crate::input::DoubleShiftDetector,
    /// Signature gates so idle refreshes skip re-blitting textures.
    pub(crate) minimap_sig: u64,
    pub(crate) terminal_sig: u64,
    /// Decoded file-type icons, keyed by SVG path.
    pub(crate) m_tabs: sync::ModelGate<TabItem>,
    pub(crate) m_tree: sync::ModelGate<TreeItem>,
    pub(crate) m_crumbs: sync::ModelGate<crate::BreadcrumbItem>,
    pub(crate) m_output_lines: sync::ModelGate<OutputLine>,
    pub(crate) m_output_runs: sync::ModelGate<TaskRunTab>,
    pub(crate) m_output_items: sync::ModelGate<TaskResultRow>,
    pub(crate) m_problems: sync::ModelGate<ProblemRow>,
    pub(crate) m_progress: sync::ModelGate<ProgressTask>,
    pub(crate) m_recents: sync::ModelGate<crate::RecentProject>,
    pub(crate) m_sessions: sync::ModelGate<slint::SharedString>,
    pub(crate) m_git_history: sync::ModelGate<GitHistoryRow>,
    pub(crate) m_menu: sync::ModelGate<MenuItem>,
    pub(crate) m_new_project_templates: sync::ModelGate<TemplateItem>,
    pub(crate) m_new_project_languages: sync::ModelGate<LanguageItem>,
    pub(crate) m_hover_lines: sync::ModelGate<HoverLine>,
    pub(crate) m_completion_entries: sync::ModelGate<CompletionEntry>,
    pub(crate) m_quickfix_items: sync::ModelGate<slint::SharedString>,
    pub(crate) m_db_sources: sync::ModelGate<slint::SharedString>,
    pub(crate) m_db_tree: sync::ModelGate<DbTreeRow>,
    pub(crate) m_db_columns: sync::ModelGate<DbGridColumn>,
    pub(crate) m_build_rows: sync::ModelGate<BuildToolRow>,
    pub(crate) m_containers_rows: sync::ModelGate<ContainerRow>,
    pub(crate) m_toolbar_run_configs: sync::ModelGate<slint::SharedString>,
    pub(crate) m_rc_items: sync::ModelGate<crate::RunConfigItem>,
    pub(crate) m_rc_options: sync::ModelGate<crate::RunConfigOptionRow>,
    pub(crate) m_rc_before: sync::ModelGate<slint::SharedString>,
    pub(crate) m_rc_toolchains: sync::ModelGate<slint::SharedString>,
    pub(crate) m_rc_toolchain_values: sync::ModelGate<slint::SharedString>,
    pub(crate) db_rows_cache: Vec<(String, String, Vec<DbCell>)>,
}

/// macOS dark-mode detection for the default theme.  `defaults read` fails
/// (non-zero) when the key is unset, which is the light mode case.
#[cfg(target_os = "macos")]
pub(crate) fn system_prefers_dark() -> bool {
    std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .eq_ignore_ascii_case("dark")
        })
        .unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn system_prefers_dark() -> bool {
    std::env::var("COLORFGBG")
        .ok()
        .and_then(|v| v.split(';').next_back()?.parse::<u8>().ok())
        .map(|bg| bg == 0 || bg == 8)
        .unwrap_or(false)
}
