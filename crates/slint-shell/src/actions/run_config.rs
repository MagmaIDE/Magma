//! Run Configurations dialog and toolbar selector wiring.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use kernel::run_config::{RunConfig, option_specs_for, split_shell_args, upsert_config};
use slint::ComponentHandle;

use crate::{AppState, AppWindow, sync::refresh};

pub(crate) const NONE_CHOICE: &str = "(none)";

/// Working form state while the Run Configurations dialog is open.
#[derive(Debug, Clone, Default)]
pub(crate) struct RunConfigDialog {
    /// Original config name being edited (None when creating a brand new one).
    pub(crate) original_name: Option<String>,
    pub(crate) name: String,
    pub(crate) command: String,
    pub(crate) args: String,
    pub(crate) cwd: String,
    pub(crate) env: String,
    pub(crate) build_before_run: Option<String>,
    pub(crate) toolchain: Option<String>,
    pub(crate) debuggable: bool,
    pub(crate) options: HashMap<String, String>,
    pub(crate) note: String,
    pub(crate) note_error: bool,
    pub(crate) has_selection: bool,
    /// True when the Slint text fields need to be hydrated from this struct.
    pub(crate) needs_hydration: bool,
}

impl RunConfigDialog {
    pub(crate) fn from_config(cfg: &RunConfig) -> Self {
        let mut env_pairs: Vec<String> = cfg.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        env_pairs.sort();
        Self {
            original_name: Some(cfg.name.clone()),
            name: cfg.name.clone(),
            command: cfg.command.clone(),
            args: cfg.args.join(" "),
            cwd: cfg.cwd.clone().unwrap_or_default(),
            env: env_pairs.join(", "),
            build_before_run: cfg.build_before_run.clone(),
            toolchain: cfg.toolchain.clone(),
            debuggable: cfg.debuggable,
            options: cfg.options.clone(),
            note: String::new(),
            note_error: false,
            has_selection: true,
            needs_hydration: true,
        }
    }

    pub(crate) fn to_run_config(&self) -> RunConfig {
        let cwd = self.cwd.trim();
        RunConfig {
            name: self.name.trim().to_string(),
            command: self.command.trim().to_string(),
            args: split_shell_args(&self.args),
            cwd: if cwd.is_empty() {
                None
            } else {
                Some(cwd.to_string())
            },
            env: parse_env_pairs(&self.env),
            build_before_run: self.build_before_run.clone(),
            debuggable: self.debuggable,
            toolchain: self.toolchain.clone(),
            options: self.options.clone(),
        }
    }
}

pub(crate) fn parse_env_pairs(raw: &str) -> HashMap<String, String> {
    let mut env = HashMap::new();
    for part in raw.split([',', ';']) {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                env.insert(key.to_string(), v.trim().to_string());
            }
        }
    }
    env
}

pub(crate) fn open(s: &mut AppState) {
    let active = s
        .editor
        .project_manager
        .run_configs
        .active
        .clone()
        .or_else(|| {
            s.editor
                .project_manager
                .run_configs
                .configs
                .first()
                .map(|c| c.name.clone())
        });
    let mut dlg = match active
        .as_deref()
        .and_then(|n| s.editor.project_manager.run_configs.named(n))
    {
        Some(cfg) => RunConfigDialog::from_config(cfg),
        None => RunConfigDialog {
            has_selection: false,
            needs_hydration: true,
            ..Default::default()
        },
    };
    if dlg.has_selection && dlg.toolchain.is_none() {
        let cfg = dlg.to_run_config();
        let (tc, _) = option_specs_for(
            &cfg,
            s.editor.toolchains.list(),
            s.editor.project_manager.project.root.as_deref(),
            &s.editor.project_manager.project.language,
        );
        dlg.toolchain = tc.map(|t| t.id.clone());
    }
    s.run_config_dialog = Some(dlg);
}

fn read_text_fields(app: &AppWindow, dlg: &mut RunConfigDialog) {
    dlg.name = app.get_rc_edit_name().to_string();
    dlg.command = app.get_rc_edit_command().to_string();
    dlg.args = app.get_rc_edit_args().to_string();
    dlg.cwd = app.get_rc_edit_cwd().to_string();
    dlg.env = app.get_rc_edit_env().to_string();
}

pub(super) fn install(app: &AppWindow, state: Rc<RefCell<AppState>>) {
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_toolbar_select_run_config(move |name| {
            let mut s = state.borrow_mut();
            let mut args = HashMap::new();
            args.insert("name".to_string(), ArgValue::String(name.to_string()));
            match execute_command(&mut s.editor, "select-config", &args) {
                Ok(()) => s.message.clear(),
                Err(e) => s.message = e,
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_select(move |name| {
            let mut s = state.borrow_mut();
            if let Some(cfg) = s.editor.project_manager.run_configs.named(&name).cloned() {
                let mut dlg = RunConfigDialog::from_config(&cfg);
                if dlg.toolchain.is_none() {
                    let (tc, _) = option_specs_for(
                        &cfg,
                        s.editor.toolchains.list(),
                        s.editor.project_manager.project.root.as_deref(),
                        &s.editor.project_manager.project.language,
                    );
                    dlg.toolchain = tc.map(|t| t.id.clone());
                }
                s.run_config_dialog = Some(dlg);
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_new(move || {
            let mut s = state.borrow_mut();
            let default_tc = s
                .editor
                .project_manager
                .project
                .root
                .as_deref()
                .and_then(|r| s.editor.toolchains.detect(r))
                .map(|t| t.id.clone());
            let mut name = "custom".to_string();
            let mut n = 2;
            while s.editor.project_manager.run_configs.named(&name).is_some() {
                name = format!("custom-{n}");
                n += 1;
            }
            s.run_config_dialog = Some(RunConfigDialog {
                original_name: None,
                name,
                toolchain: default_tc,
                has_selection: true,
                needs_hydration: true,
                ..Default::default()
            });
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_duplicate(move || {
            let mut s = state.borrow_mut();
            if let (Some(a), Some(dlg)) = (weak.upgrade(), s.run_config_dialog.as_mut()) {
                read_text_fields(&a, dlg);
            }
            if let Some(mut copy) = s.run_config_dialog.clone() {
                if copy.has_selection {
                    let base = if copy.name.trim().is_empty() {
                        "custom"
                    } else {
                        copy.name.trim()
                    };
                    let mut name = format!("{base}-copy");
                    let mut n = 2;
                    while s.editor.project_manager.run_configs.named(&name).is_some() {
                        name = format!("{base}-copy-{n}");
                        n += 1;
                    }
                    copy.original_name = None;
                    copy.name = name;
                    copy.note = "Unsaved copy".to_string();
                    copy.note_error = false;
                    copy.needs_hydration = true;
                    s.run_config_dialog = Some(copy);
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_delete(move || {
            let mut s = state.borrow_mut();
            if let Some(orig) = s
                .run_config_dialog
                .as_ref()
                .and_then(|d| d.original_name.clone())
            {
                s.editor.project_manager.run_configs.remove(&orig);
                if let Some(root) = s.editor.project_manager.project.root.clone() {
                    let _ = s.editor.project_manager.run_configs.save(&root);
                }
            }
            open(&mut s);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_field_edited(move || {
            let mut s = state.borrow_mut();
            if let (Some(a), Some(dlg)) = (weak.upgrade(), s.run_config_dialog.as_mut()) {
                read_text_fields(&a, dlg);
                dlg.note.clear();
                dlg.note_error = false;
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_before_changed(move |val| {
            let mut s = state.borrow_mut();
            if let Some(dlg) = s.run_config_dialog.as_mut() {
                dlg.build_before_run = if val.as_str() == NONE_CHOICE || val.is_empty() {
                    None
                } else {
                    Some(val.to_string())
                };
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_toolchain_changed(move |val| {
            let mut s = state.borrow_mut();
            if let Some(dlg) = s.run_config_dialog.as_mut() {
                dlg.toolchain = if val.as_str() == NONE_CHOICE || val.is_empty() {
                    None
                } else {
                    Some(val.to_string())
                };
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_debuggable_toggled(move || {
            let mut s = state.borrow_mut();
            if let (Some(a), Some(dlg)) = (weak.upgrade(), s.run_config_dialog.as_mut()) {
                dlg.debuggable = a.get_rc_edit_debuggable();
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_set_option(move |key, val| {
            let mut s = state.borrow_mut();
            if let Some(dlg) = s.run_config_dialog.as_mut() {
                if val.is_empty() {
                    dlg.options.remove(key.as_str());
                } else {
                    dlg.options.insert(key.to_string(), val.to_string());
                }
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_reset_option(move |key| {
            let mut s = state.borrow_mut();
            if let Some(dlg) = s.run_config_dialog.as_mut() {
                dlg.options.remove(key.as_str());
            }
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_save(move || {
            let mut s = state.borrow_mut();
            save_dialog(&weak, &mut s, false);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_save_and_run(move || {
            let mut s = state.borrow_mut();
            save_dialog(&weak, &mut s, true);
            refresh(&weak, &mut s);
        });
    }
    {
        let state = Rc::clone(&state);
        let weak = app.as_weak();
        app.on_rc_close(move || {
            let mut s = state.borrow_mut();
            s.run_config_dialog = None;
            refresh(&weak, &mut s);
        });
    }
}

fn save_dialog(weak: &slint::Weak<AppWindow>, s: &mut AppState, and_run: bool) {
    let Some(a) = weak.upgrade() else { return };
    let Some(dlg) = s.run_config_dialog.as_mut() else {
        return;
    };
    read_text_fields(&a, dlg);
    let original = dlg.original_name.clone();
    let cfg = dlg.to_run_config();
    match upsert_config(&mut s.editor, original, cfg) {
        Ok(name) => {
            if let Some(dlg) = s.run_config_dialog.as_mut() {
                dlg.original_name = Some(name.clone());
                dlg.note = format!("Saved '{name}'");
                dlg.note_error = false;
            }
            if and_run {
                s.run_config_dialog = None;
                let mut args = HashMap::new();
                args.insert("name".to_string(), ArgValue::String(name));
                match execute_command(&mut s.editor, "run-config", &args) {
                    Ok(()) => {
                        s.message.clear();
                        s.bottom = 2;
                    }
                    Err(e) => s.message = e,
                }
            }
        }
        Err(e) => {
            if let Some(dlg) = s.run_config_dialog.as_mut() {
                dlg.note = e;
                dlg.note_error = true;
            }
        }
    }
}
