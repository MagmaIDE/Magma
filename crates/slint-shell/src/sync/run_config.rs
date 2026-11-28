//! Run Configurations toolbar selector and dialog projection.

use kernel::run_config::{format_command_preview, option_specs_for};
use slint::{ModelRc, SharedString, VecModel};

use crate::actions::run_config::NONE_CHOICE;
use crate::{AppState, AppWindow, RunConfigItem, RunConfigOptionRow};

fn toolchain_display(id: &str) -> String {
    let suffix = id.split('.').nth(1).unwrap_or(id);
    match suffix {
        "cmake" => "CMake".to_string(),
        "uv" => "uv".to_string(),
        "node" => "npm".to_string(),
        "pnpm" => "pnpm".to_string(),
        "sbt" => "sbt".to_string(),
        "scala-cli" => "Scala CLI".to_string(),
        "toolchain" | "cli" => {
            let lang = id.split('.').next().unwrap_or(id);
            capitalize(lang)
        }
        other => capitalize(other),
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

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
    state.m_rc_items.set(items, |m| app.set_rc_items(m));

    let mut before_choices: Vec<SharedString> = vec![NONE_CHOICE.into()];
    for c in &state.editor.project_manager.run_configs.configs {
        if c.name != dlg.name {
            before_choices.push(c.name.as_str().into());
        }
    }
    state
        .m_rc_before
        .set(before_choices, |m| app.set_rc_before_choices(m));

    // Only offer toolchains detected in this project (plus the config's own
    // toolchain if set), with human-readable labels instead of raw plugin ids.
    let mut tc_labels: Vec<SharedString> = vec![NONE_CHOICE.into()];
    let mut tc_values: Vec<SharedString> = vec![NONE_CHOICE.into()];
    let root = state.editor.project_manager.project.root.as_deref();
    if let Some(r) = root {
        for tc in state.editor.toolchains.detect_all(r) {
            let val: SharedString = tc.id.as_str().into();
            if !tc_values.contains(&val) {
                tc_labels.push(toolchain_display(&tc.id).into());
                tc_values.push(val);
            }
        }
    }
    if let Some(cur_id) = dlg.toolchain.as_deref() {
        let val: SharedString = cur_id.into();
        if !tc_values.contains(&val) {
            tc_labels.push(toolchain_display(cur_id).into());
            tc_values.push(val);
        }
    }
    state
        .m_rc_toolchains
        .set(tc_labels, |m| app.set_rc_toolchain_choices(m));
    state
        .m_rc_toolchain_values
        .set(tc_values, |m| app.set_rc_toolchain_values(m));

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
        let tc_display = dlg
            .toolchain
            .as_deref()
            .map(toolchain_display)
            .unwrap_or_else(|| NONE_CHOICE.to_string());
        app.set_rc_edit_toolchain(tc_display.into());
        app.set_rc_edit_debuggable(dlg.debuggable);
    }

    app.set_rc_has_selection(dlg.has_selection);
    app.set_rc_note(dlg.note.as_str().into());
    app.set_rc_note_error(dlg.note_error);

    if !dlg.has_selection {
        state
            .m_rc_options
            .set(Vec::new(), |m| app.set_rc_option_rows(m));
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
    app.set_rc_toolchain_label(
        tc.map(|t| toolchain_display(&t.id))
            .unwrap_or_default()
            .into(),
    );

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
    state
        .m_rc_options
        .set(opt_rows, |m| app.set_rc_option_rows(m));

    let (resolved_args, resolved_env) = draft.resolve_invocation(&specs);
    let preview = format_command_preview(&draft.command, &resolved_args, &resolved_env);
    app.set_rc_preview(preview.into());
}
