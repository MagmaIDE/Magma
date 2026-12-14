//! Plugins Marketplace callback wiring for the standalone SettingsWindow.

use std::cell::RefCell;
use std::rc::Rc;

use kernel::state::{persist, plugin_marketplace};
use slint::ComponentHandle;

use crate::{AppState, AppWindow, SettingsWindow, sync::refresh};

/// Trigger the initial catalog load when the Plugins settings page is opened.
pub(crate) fn ensure_catalog_loaded(s: &mut AppState) {
    if !s.editor.plugin_marketplace.loaded && !s.editor.plugin_marketplace.loading {
        plugin_marketplace::start_refresh(&mut s.editor);
    }
}

pub(crate) fn install_window(
    app: &AppWindow,
    settings_win: &SettingsWindow,
    state: Rc<RefCell<AppState>>,
) {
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

            // Apply immediately in-session as well as persisting for next startup.
            let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
            let expr = if enabled {
                format!(r#"(do (plugin/enable "{escaped}") (plugin/relight-buffers))"#)
            } else {
                format!(r#"(plugin/unload "{escaped}")"#)
            };
            if let Some(mut rt) = s.editor.runtime.take() {
                let _ = rt.eval_result(&mut s.editor, &expr);
                s.editor.runtime = Some(rt);
            }

            s.theme_name.clear();
            s.editor
                .invalidation
                .mark(kernel::render::damage::DirtyMask::SURFACE);
            s.editor.frame_dirty = true;
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_plugin_install(move |repo, name| {
            let mut s = state.borrow_mut();
            let hint = (!name.is_empty()).then(|| name.to_string());
            if let Err(e) = plugin_marketplace::start_install(&mut s.editor, repo.to_string(), hint)
            {
                s.editor.plugin_marketplace.set_status(e, true);
            }
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        let sw_weak = settings_win.as_weak();
        settings_win.on_plugin_install_url(move |url| {
            let mut s = state.borrow_mut();
            match plugin_marketplace::start_install(&mut s.editor, url.to_string(), None) {
                Ok(()) => {
                    if let Some(sw) = sw_weak.upgrade() {
                        sw.set_plugin_custom_url("".into());
                    }
                }
                Err(e) => {
                    s.editor.plugin_marketplace.set_status(e, true);
                }
            }
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_plugin_update(move |name| {
            let mut s = state.borrow_mut();
            if let Err(e) = plugin_marketplace::start_update(&mut s.editor, name.to_string()) {
                s.editor.plugin_marketplace.set_status(e, true);
            }
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_plugin_uninstall(move |name| {
            let mut s = state.borrow_mut();
            if let Err(e) = plugin_marketplace::start_uninstall(&mut s.editor, name.to_string()) {
                s.editor.plugin_marketplace.set_status(e, true);
            }
            s.theme_name.clear();
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_plugin_refresh_registry(move || {
            let mut s = state.borrow_mut();
            s.editor.plugin_marketplace.clear_status();
            plugin_marketplace::start_refresh(&mut s.editor);
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        let sw_weak = settings_win.as_weak();
        settings_win.on_plugin_filter_changed(move || {
            let mut s = state.borrow_mut();
            if let Some(sw) = sw_weak.upgrade() {
                s.plugin_filter = sw.get_plugin_filter().to_string();
            }
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        settings_win.on_plugin_category_changed(move |cat| {
            let mut s = state.borrow_mut();
            s.plugin_category_filter = cat.to_string();
            s.settings_rows_dirty = true;
            refresh(&weak, &mut s);
        });
    }
}
