//! Agent tool-window sync for the refresh pass: transcript, connections,
//! onboarding state, and composer controls.

use slint::{ModelRc, VecModel};

use crate::{AppState, AppWindow, projection};

pub(super) fn sync(app: &AppWindow, state: &mut AppState) {
    // Load persisted agent sessions once per opened project root.
    let project_root = state.editor.project_manager.project.root.clone();
    if project_root.is_some() && state.agent_sessions_loaded_root != project_root {
        state.agent_sessions_loaded_root = project_root;
        kernel::agent::checkpoints::load_persisted_sessions(&mut state.editor);
    }

    let attachment_labels = projection::attachment_labels(state);
    let live_prompt = app.get_agent_prompt().to_string();
    let ed = &mut state.editor;
    app.set_agent_open(state.agent_open);
    app.set_agent_mode(state.agent_mode.as_str().into());
    app.set_agent_entries(ModelRc::new(VecModel::from(projection::agent_entries(
        ed,
        state.agent_active,
        &state.agent_expanded,
    ))));
    app.set_agent_sessions(ModelRc::new(VecModel::from(
        projection::agent_session_chips(ed, state.agent_active, &state.agent_session_search),
    )));
    app.set_agent_active_session_title(
        projection::agent_active_session_title(ed, state.agent_active).into(),
    );
    app.set_agent_active_session_status(
        projection::agent_active_session_status(ed, state.agent_active).into(),
    );
    app.set_agent_running(projection::agent_running(ed, state.agent_active));
    app.set_agent_turns_left(projection::agent_turns_left(ed, state.agent_active));
    app.set_agent_dock_width(state.agent_dock_width);
    app.set_agent_phase(projection::agent_phase(ed, state.agent_active).into());
    app.set_agent_phase_detail(projection::agent_phase_detail(ed, state.agent_active).into());
    app.set_agent_approval(projection::agent_approval(ed, state.agent_active));
    app.set_agent_diff_lines(ModelRc::new(VecModel::from(projection::agent_diff_lines(
        ed,
        state.agent_active,
    ))));
    app.set_agent_files(ModelRc::new(VecModel::from(projection::agent_files(
        ed,
        state.agent_active,
    ))));
    app.set_agent_todos(ModelRc::new(VecModel::from(projection::agent_todos(
        ed,
        state.agent_active,
    ))));
    app.set_agent_changed_count(projection::agent_changed_count(ed, state.agent_active));
    app.set_agent_can_execute_plan(projection::agent_can_execute_plan(ed, state.agent_active));
    app.set_agent_can_continue(projection::agent_can_continue(ed, state.agent_active));
    app.set_agent_usage_label(projection::agent_usage_label(ed, state.agent_active).into());
    app.set_agent_queued_count(projection::agent_queued_count(ed, state.agent_active));
    app.set_agent_mentions(ModelRc::new(VecModel::from(projection::agent_mentions(
        ed,
        &live_prompt,
    ))));

    // Model catalogs for connected providers refresh lazily; the dock being
    // open is the trigger (the fetch is guarded against duplication).
    if state.agent_open {
        kernel::agent::connections::ensure_catalogs(ed);
    }

    // ── Connections + onboarding ─────────────────────────────────────────
    app.set_agent_connected(ed.agent_connections.any_connected());
    app.set_agent_provider_cards(ModelRc::new(VecModel::from(projection::provider_cards(ed))));
    let (auth_active, auth) = projection::auth_panel(ed);
    app.set_agent_auth_active(auth_active);
    app.set_agent_auth(auth);

    // ── Composer ─────────────────────────────────────────────────────────
    app.set_agent_attachments(ModelRc::new(VecModel::from(
        attachment_labels
            .into_iter()
            .map(Into::into)
            .collect::<Vec<slint::SharedString>>(),
    )));
    app.set_agent_provider_choice(projection::active_provider_choice(ed));
    app.set_agent_provider_choices(ModelRc::new(VecModel::from(projection::provider_choices(
        ed,
    ))));
    app.set_agent_model_choice(projection::active_model_choice(ed));
    app.set_agent_model_choices(ModelRc::new(VecModel::from(projection::model_choices(
        ed,
        &state.agent_model_search,
    ))));
    app.set_agent_reasoning_supported(projection::reasoning_supported(ed));
    app.set_agent_reasoning_label(projection::reasoning_label(ed).into());
    app.set_agent_reasoning_choices(ModelRc::new(VecModel::from(projection::reasoning_choices(
        ed,
    ))));
    app.set_agent_send_blocked_reason(projection::send_blocked_reason(ed).into());

    // ── Dialog sync ────────────────────────────────────────────────────────
    // The unsaved-changes dialog projects the live dirty set: buffers that
    // finish saving while it is open drop off the list.
    app.set_quit_confirm_visible(state.quit_confirm_visible);
    if state.quit_confirm_visible {
        let dirty = ed.dirty_buffer_names();
        let n = dirty.len();
        app.set_quit_confirm_message(if n == 1 {
            "Save changes to this file before quitting?".into()
        } else {
            format!("Save changes to these {n} files before quitting?").into()
        });
        app.set_quit_confirm_files(dirty.join("\n").into());
    }

    // ── Install offers ─────────────────────────────────────────────────
    // One pending offer projects as a modal; the answer routes back
    // through `offer:accept` / `offer:decline`.
    let offer = ed.chrome.offers.front();
    app.set_offer_visible(offer.is_some());
    if let Some(offer) = offer {
        app.set_offer_title(offer.title.as_str().into());
        app.set_offer_body(offer.body.as_str().into());
        app.set_offer_accept_label(
            match offer.kind.as_str() {
                "plugin" => "Enable",
                _ => "Install",
            }
            .into(),
        );
    }
    if state.plugin_marketplace_epoch != ed.plugin_marketplace.epoch {
        state.plugin_marketplace_epoch = ed.plugin_marketplace.epoch;
        state.settings_rows_dirty = true;
        state.theme_name.clear();
    }
    // Re-project rows into the standalone SettingsWindow only when something
    // relevant changed: rebuilding the model mid-keystroke would clobber
    // in-progress text edits.
    if state.settings_visible && state.settings_rows_dirty {
        state.settings_rows_dirty = false;
        if let Some(sw) = state.settings_win.upgrade() {
            sw.set_rows(ModelRc::new(VecModel::from(projection::settings_rows(
                ed,
                state.settings_category,
                &state.settings_search,
            ))));
            let filter = if !state.plugin_filter.is_empty() {
                state.plugin_filter.as_str()
            } else {
                state.settings_search.as_str()
            };
            sw.set_plugin_rows(ModelRc::new(VecModel::from(projection::plugin_rows(
                ed, filter,
            ))));
            sw.set_catalog_rows(ModelRc::new(VecModel::from(
                projection::catalog_plugin_rows(ed, filter, &state.plugin_category_filter),
            )));
            sw.set_plugin_installed_count(ed.plugin_registry.count() as i32);
            sw.set_plugin_catalog_total_count(ed.plugin_marketplace.entries.len() as i32);
            sw.set_plugin_catalog_loading(ed.plugin_marketplace.loading);
            sw.set_plugin_catalog_error(
                ed.plugin_marketplace
                    .error
                    .as_deref()
                    .unwrap_or_default()
                    .into(),
            );
            sw.set_plugin_status_message(
                ed.plugin_marketplace
                    .status_message
                    .as_deref()
                    .unwrap_or_default()
                    .into(),
            );
            sw.set_plugin_status_is_error(ed.plugin_marketplace.status_is_error);
            sw.set_keybinding_rows(ModelRc::new(VecModel::from(projection::keybinding_rows(
                ed,
                &state.settings_search,
            ))));
        }
    }
}
