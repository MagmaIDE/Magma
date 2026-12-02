//! Settings and dialog wiring.  Every change is applied immediately through
//! the same paths the egui shell uses — `Editor.options` for registry
//! options, `Editor.font_config` for fonts — so there is no staged local
//! state and closing the window never discards anything.

use std::cell::RefCell;
use std::rc::Rc;

use kernel::state::persist;
use slint::ComponentHandle;

use super::fonts::{FontChanges, apply_fonts, collect_available_fonts};
use crate::{AppState, AppWindow, SettingsWindow, sync::refresh};

// Settings information architecture.  Categories beyond the option
// registry's own are the Plugins page (registry options + per-plugin
// toggles), the Agent page (behavior options; provider connections live in
// the Agent panel).
pub(super) const CATEGORY_APPEARANCE: i32 = 0;

/// The highest valid settings category — keep in sync with the view's
/// sidebar and page branches.
pub(super) const CATEGORY_LAST: i32 = 5;

pub(super) fn install(_app: &AppWindow, _state: Rc<RefCell<AppState>>) {}

pub(crate) fn install_window(
    app: &AppWindow,
    settings_win: &SettingsWindow,
    state: Rc<RefCell<AppState>>,
) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        let sw_weak = settings_win.as_weak();
        settings_win.on_apply_font_settings(move || {
            let Some(sw) = sw_weak.upgrade() else {
                return;
            };
            let app_font_name = sw.get_settings_app_font_name().to_string();
            let app_font_size: f32 = sw.get_settings_app_font_size() as f32;
            let editor_font_name = sw.get_settings_editor_font_name().to_string();
            let editor_font_size: f32 = sw.get_settings_editor_font_size() as f32;
            let ligatures = sw.get_settings_ligatures();

            let mut s = state.borrow_mut();
            apply_fonts(
                &weak,
                &mut s,
                FontChanges {
                    app_font_name,
                    app_font_size,
                    editor_font_name,
                    editor_font_size,
                    ligatures,
                },
            );
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_set_option(move |name, value| {
            let mut s = state.borrow_mut();
            s.editor.options.insert(name.to_string(), value.to_string());
            persist::save_settings(&s.editor);
            // Chrome-relevant options need the shell to re-read them.
            if name == "gui-theme" {
                s.theme_name.clear();
            }
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_reset_option(move |name| {
            let mut s = state.borrow_mut();
            if let Some(spec) = kernel::state::options::OPTION_SPECS
                .iter()
                .find(|sp| sp.name == name.as_str())
            {
                s.editor
                    .options
                    .insert(spec.name.to_string(), spec.default.to_string());
                if spec.name == "gui-theme" {
                    s.theme_name.clear();
                }
            } else {
                s.editor.options.remove(&name.to_string());
            }
            persist::save_settings(&s.editor);
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_plugin_toggled(move |name, enabled| {
            let mut s = state.borrow_mut();
            let mut disabled = crate::projection::disabled_plugins(&s.editor);
            if enabled {
                disabled.retain(|n| n != name.as_str());
            } else if !disabled.iter().any(|n| n == name.as_str()) {
                disabled.push(name.to_string());
            }
            if disabled.is_empty() {
                s.editor.options.remove("plugins-disabled");
            } else {
                s.editor
                    .options
                    .insert("plugins-disabled".into(), disabled.join(","));
            }
            persist::save_settings(&s.editor);
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        let sw_weak = settings_win.as_weak();
        settings_win.on_search_changed(move || {
            let mut s = state.borrow_mut();
            if let Some(sw) = sw_weak.upgrade() {
                s.settings_search = sw.get_settings_search().to_string();
            }
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        let sw_weak = settings_win.as_weak();
        settings_win.on_select_category(move |category| {
            let category = category.clamp(0, CATEGORY_LAST);
            if let Some(sw) = sw_weak.upgrade() {
                sw.set_settings_category(category);
            }
            let mut s = state.borrow_mut();
            s.settings_category = category;
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_rebind_key(move |layer, old_key, new_key, command| {
            let new_key = new_key.trim().to_string();
            if new_key.is_empty() {
                return;
            }
            let mut s = state.borrow_mut();
            let layer_str = layer.to_string();
            let old_str = old_key.to_string();
            let cmd_str = command.to_string();
            if layer_str.is_empty() || layer_str == "global" {
                s.editor.keymaps.unset(&old_str);
                s.editor.keymaps.set(&new_key, &cmd_str);
            } else {
                s.editor.keymaps.unset_layer(&layer_str, &old_str);
                s.editor.keymaps.set_layer(&layer_str, &new_key, &cmd_str);
            }
            s.editor
                .user_keybinds
                .retain(|kb| !(kb.layer == layer_str && kb.command == cmd_str));
            s.editor
                .user_keybinds
                .push(kernel::state::settings::PersistedKeybind {
                    layer: layer_str,
                    old_key: old_str,
                    new_key: new_key.clone(),
                    command: cmd_str.clone(),
                });
            kernel::state::persist::save_settings(&s.editor);
            s.message = format!("Rebound `{cmd_str}` to `{new_key}`");
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let sw_weak = settings_win.as_weak();
        settings_win.on_dismiss(move || {
            state.borrow_mut().settings_visible = false;
            if let Some(sw) = sw_weak.upgrade() {
                logging::LogErr::log_err(sw.hide());
            }
        });
    }
    {
        let state = Rc::clone(&state);
        settings_win.window().on_close_requested(move || {
            state.borrow_mut().settings_visible = false;
            slint::CloseRequestResponse::HideWindow
        });
    }
}

/// Show the standalone settings window on the given category, re-reading every
/// field from live editor state.
pub(crate) fn open(_weak: &slint::Weak<AppWindow>, s: &mut AppState, category: i32) {
    let Some(sw) = s.settings_win.upgrade() else {
        return;
    };
    s.settings_visible = true;
    s.settings_category = category;
    s.settings_rows_dirty = true;
    sw.set_settings_category(category);
    sw.set_settings_app_font_name(s.app_font_name.clone().into());
    sw.set_settings_app_font_size(s.app_font_size as i32);
    sw.set_settings_editor_font_name(s.editor.font_config.family.clone().into());
    sw.set_settings_editor_font_size(s.editor.font_config.size as i32);
    sw.set_settings_ligatures(s.editor.font_config.ligatures);
    let fonts: Vec<slint::SharedString> = collect_available_fonts(&s.editor, &s.app_font_name)
        .into_iter()
        .map(Into::into)
        .collect();
    sw.set_available_fonts(slint::ModelRc::new(slint::VecModel::from(fonts)));
    logging::LogErr::log_err(sw.show());
}

/// `command()` cases routed from the shared dispatcher.
pub(super) fn command(weak: &slint::Weak<AppWindow>, s: &mut AppState, command: &str) {
    use super::picker::{self, PickerKind};
    match command {
        "dialog:settings" => {
            let category = match s.settings_category {
                0..=CATEGORY_LAST => s.settings_category,
                _ => CATEGORY_APPEARANCE,
            };
            open(weak, s, category);
        }
        // The four former navigation dialogs are real surfaces now: the
        // picker for files/symbols/buffers/commands, the find bar for
        // buffer search, the dock's search input for the project.  None of
        // them executes free text on Enter.
        "dialog:find" => {
            s.find_visible = true;
            s.find_replace_visible = false;
            s.editor.frame_dirty = true;
            refresh(weak, s);
        }
        "dialog:replace" => {
            s.find_visible = true;
            s.find_replace_visible = true;
            s.editor.frame_dirty = true;
            refresh(weak, s);
        }
        "dialog:project-find" => picker::open(
            weak,
            s,
            PickerKind::SearchEverywhere(kernel::state::navigation::SearchScope::Text),
        ),
        "dialog:goto-file" => picker::open(weak, s, PickerKind::Files),
        "dialog:goto-symbol" => picker::open(weak, s, PickerKind::Symbols),
        "dialog:buffers" => picker::open(weak, s, PickerKind::Buffers),
        "dialog:search-everywhere" => picker::open(
            weak,
            s,
            PickerKind::SearchEverywhere(kernel::state::navigation::SearchScope::All),
        ),
        "dialog:run-command" => picker::open(weak, s, PickerKind::Commands),
        "dialog:goto-line" => picker::open(weak, s, PickerKind::GotoLine),
        c if c.starts_with("settings:theme:") => {
            let name = c.trim_start_matches("settings:theme:");
            s.editor.options.insert("gui-theme".into(), name.into());
            persist::save_settings(&s.editor);
            s.theme_name.clear();
        }
        _ => {}
    }
}
