//! Run Configurations toolbar selector and dialog projection.

use kernel::run_config::{format_command_preview, option_specs_for};
use slint::{ModelRc, SharedString, VecModel};

use crate::actions::run_config::NONE_CHOICE;
use crate::{AppState, AppWindow, RunConfigItem, RunConfigOptionRow};

pub(super) fn sync(app: &AppWindow, state: &mut AppState) {
    // ── Toolbar selector ─────────────────────────────────────────────────
    let names: Vec<SharedString> = state
        .editor
        .project_manager
        .run_configs
        .configs
        .iter()
        .map(|c| SharedString::from(c.name.as_str()))
        .collect();
    state
        .m_toolbar_run_configs
        .set(names, |m| app.set_toolbar_run_configs(m));
    let active = state
        .editor
        .project_manager
        .run_configs
        .active
        .as_deref()
        .unwrap_or("");
    app.set_toolbar_active_run_config(active.into());

    // ── Dialog overlay ───────────────────────────────────────────────────
    let visible = state.run_config_dialog.is_some();
    app.set_rc_dialog_visible(visible);
    let Some(dlg) = state.run_config_dialog.as_mut() else {
        return;
    };

    let selected_orig = dlg.original_name.clone();
    let active_name = state
        .editor
        .project_manager
        .run_configs
        .active
        .as_deref()
        .unwrap_or("");

    let items: Vec<RunConfigItem> = state
        .editor
        .project_manager
        .run_configs
        .configs
        .iter()
        .map(|c| {
            let detail = if c.args.is_empty() {
                c.command.clone()
            } else {
                format!("{} {}", c.command, c.args.join(" "))
            };
            RunConfigItem {
                name: c.name.as_str().into(),
                detail: detail.into(),
                active: c.name == active_name,
                selected: selected_orig.as_deref() == Some(c.name.as_str()),
                debuggable: c.debuggable,
            }
        })
        .collect();
    app.set_rc_items(ModelRc::new(VecModel::from(items)));

    let mut before_choices: Vec<SharedString> = vec![NONE_CHOICE.into()];
    for c in &state.editor.project_manager.run_configs.configs {
        if c.name != dlg.name {
            before_choices.push(c.name.as_str().into());
        }
    }
    app.set_rc_before_choices(ModelRc::new(VecModel::from(before_choices)));

    let mut tc_choices: Vec<SharedString> = vec![NONE_CHOICE.into()];
    let root = state.editor.project_manager.project.root.as_deref();
    if let Some(r) = root {
        for tc in state.editor.toolchains.detect_all(r) {
            tc_choices.push(tc.id.as_str().into());
        }
    }
    for tc in state.editor.toolchains.list() {
        let id: SharedString = tc.id.as_str().into();
        if !tc_choices.contains(&id) {
            tc_choices.push(id);
        }
    }
    app.set_rc_toolchain_choices(ModelRc::new(VecModel::from(tc_choices)));

    if dlg.needs_hydration {
        dlg.needs_hydration = false;
        app.set_rc_edit_name(dlg.name.as_str().into());
        app.set_rc_edit_command(dlg.command.as_str().into());
        app.set_rc_edit_args(dlg.args.as_str().into());
        app.set_rc_edit_cwd(dlg.cwd.as_str().into());
        app.set_rc_edit_env(dlg.env.as_str().into());
        app.set_rc_edit_before(
            dlg.build_before_run
                .as_deref()
                .unwrap_or(NONE_CHOICE)
                .into(),
        );
        app.set_rc_edit_toolchain(dlg.toolchain.as_deref().unwrap_or(NONE_CHOICE).into());
        app.set_rc_edit_debuggable(dlg.debuggable);
    }

    app.set_rc_has_selection(dlg.has_selection);
    app.set_rc_note(dlg.note.as_str().into());
    app.set_rc_note_error(dlg.note_error);

    if !dlg.has_selection {
        app.set_rc_option_rows(ModelRc::new(VecModel::from(Vec::<RunConfigOptionRow>::new())));
        app.set_rc_toolchain_label("".into());
        app.set_rc_preview("".into());
        return;
    }

    let draft = dlg.to_run_config();
    let (tc, specs) = option_specs_for(
        &draft,
        state.editor.toolchains.list(),
        root,
        &state.editor.project_manager.project.language,
    );
    app.set_rc_toolchain_label(tc.map(|t| t.id.as_str()).unwrap_or("").into());

    let opt_rows: Vec<RunConfigOptionRow> = specs
        .iter()
        .map(|spec| {
            let current = dlg
                .options
                .get(&spec.key)
                .cloned()
                .unwrap_or_else(|| spec.default.clone());
            let int_value: i32 = current.parse().unwrap_or(0);
            let choices: Vec<SharedString> = spec
                .choices
                .iter()
                .map(|c| SharedString::from(c.as_str()))
                .collect();
            let modified = dlg
                .options
                .get(&spec.key)
                .is_some_and(|v| v != &spec.default);
            RunConfigOptionRow {
                key: spec.key.as_str().into(),
                label: spec.label.as_str().into(),
                description: spec.description.as_str().into(),
                kind: spec.kind.as_str().into(),
                value: current.into(),
                int_value,
                choices: ModelRc::new(VecModel::from(choices)),
                modified,
            }
        })
        .collect();
    app.set_rc_option_rows(ModelRc::new(VecModel::from(opt_rows)));

    let (resolved_args, resolved_env) = draft.resolve_invocation(&specs);
    let preview = format_command_preview(&draft.command, &resolved_args, &resolved_env);
    app.set_rc_preview(preview.into());
}
