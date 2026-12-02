//! New Project wizard — state, actions, and projection for the
//! NewProjectView overlay.  The registry and generation live in the kernel
//! (`kernel::templates`); this module only browses, validates, and submits.

use std::collections::HashMap;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;

mod lifecycle;
mod projection;
mod validation;
use projection::{
    build_template_vars, build_var_values, empty_item, language_items, language_sections,
    template_item, toolchain_status,
};
use validation::{VarValue, field_errors, validate};

use crate::{AppState, AppWindow, TemplateItem, sync};

#[derive(Default)]
pub struct NewProjectState {
    pub visible: bool,
    /// Whether the form currently validates; synced from the last refresh
    /// so the keyboard path can gate Return without touching the window.
    pub can_create: bool,
    /// Index into the filtered template list.
    selected: usize,
    /// Selected language section: `None` shows all templates; `Some(lang)`
    /// filters to that raw language id (`""` = General).
    language: Option<String>,
    /// Template ids in display order (filtered by language and search text).
    filtered: Vec<String>,
    /// The selected template's editable options (excluding `project_name`).
    vars: Vec<VarValue>,
    /// Template id whose `TemplateVar` model is currently mounted in Slint.
    /// Re-projecting the model only when this changes preserves focus in
    /// text inputs and open dropdowns while the user edits options.
    vars_template_id: Option<String>,
    /// toolchain id → availability message; "" means available.  PATH
    /// lookups are cached per id so refreshes never rescan.
    availability: HashMap<String, String>,
    /// Failure from the last create attempt, shown until the next action.
    note: String,
}

pub fn open(weak: &slint::Weak<AppWindow>, s: &mut AppState) {
    if s.new_project.visible {
        return;
    }
    lifecycle::reset_for_open(&mut s.new_project, &mut s.editor.integrations.template_jobs);
    let dest = s
        .editor
        .project_manager
        .project
        .root
        .as_ref()
        .and_then(|r| r.parent().map(|p| p.to_string_lossy().into_owned()))
        .or_else(|| std::env::var("HOME").ok())
        .unwrap_or_default();
    if let Some(app) = weak.upgrade() {
        app.set_new_project_search("".into());
        app.set_new_project_name("".into());
        app.set_new_project_dest(dest.into());
    }
    s.editor.frame_dirty = true;
}

pub fn close(s: &mut AppState) {
    s.new_project.visible = false;
    s.editor.frame_dirty = true;
}

/// Route a `new-project:*` command from the shared dispatcher.
pub fn command(weak: &slint::Weak<AppWindow>, s: &mut AppState, cmd: &str) {
    let Some(app) = weak.upgrade() else {
        return;
    };
    let rest = cmd.strip_prefix("new-project:").unwrap_or(cmd);
    match rest {
        "close" => close(s),
        "create" => create(&app, s),
        "browse" => browse(&app, s),
        "search-changed" => s.new_project.selected = 0,
        "name-changed" | "dest-changed" => {}
        _ => {
            if let Some(index) = rest.strip_prefix("select:") {
                s.new_project.selected = index.parse().unwrap_or(0);
            } else if let Some(index) = rest.strip_prefix("language:") {
                let sections = language_sections(&s.editor);
                if let Some((lang, _)) = sections.get(index.parse().unwrap_or(0)) {
                    s.new_project.language = lang.clone();
                }
                s.new_project.selected = 0;
            } else if let Some(delta) = rest.strip_prefix("move:") {
                let delta: i32 = delta.parse().unwrap_or(0);
                s.new_project.selected = (s.new_project.selected as i32 + delta).max(0) as usize;
            } else if let Some(pair) = rest.strip_prefix("var:")
                && let Some((key, value)) = pair.split_once('=')
            {
                for var in &mut s.new_project.vars {
                    if var.key == key {
                        var.value = value.to_string();
                    }
                }
            }
        }
    }
    s.editor.frame_dirty = true;
    sync::refresh(weak, s);
}

fn browse(app: &AppWindow, _s: &mut AppState) {
    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
        app.set_new_project_dest(dir.to_string_lossy().into_owned().into());
    }
}

fn create(app: &AppWindow, s: &mut AppState) {
    let template_id = s.new_project.filtered.get(s.new_project.selected).cloned();
    let Some(template_id) = template_id else {
        return;
    };
    let name = app.get_new_project_name().trim().to_string();
    let dest_parent = app.get_new_project_dest().trim().to_string();
    let dest = std::path::Path::new(&dest_parent).join(&name);
    let mut vars = HashMap::new();
    for var in &s.new_project.vars {
        if !var.value.is_empty() {
            vars.insert(var.key.clone(), var.value.clone());
        }
    }
    let vars_json = serde_json::to_string(&vars).unwrap_or_else(|_| "{}".into());

    let mut args = HashMap::new();
    args.insert("template".to_string(), ArgValue::String(template_id));
    args.insert(
        "dest".to_string(),
        ArgValue::Path(dest.to_string_lossy().into_owned()),
    );
    args.insert("name".to_string(), ArgValue::String(name));
    args.insert("vars".to_string(), ArgValue::String(vars_json));
    match execute_command(&mut s.editor, "new-project", &args) {
        Ok(()) => s.new_project.note.clear(),
        Err(e) => s.new_project.note = e,
    }
}

/// Push the wizard's full state into the view.  Called from `sync::refresh`.
pub fn sync(app: &AppWindow, s: &mut AppState) {
    let visible = s.new_project.visible;
    app.set_new_project_visible(visible);
    app.set_new_project_solo(visible && s.editor.project_manager.project.root.is_none());
    if !visible {
        return;
    }
    let search = app.get_new_project_search().to_string();
    let needle = search.to_lowercase();
    let name = app.get_new_project_name().trim().to_string();
    let dest = app.get_new_project_dest().trim().to_string();

    let editor = &mut s.editor;
    let sections = language_sections(editor);
    if !sections.iter().any(|(l, _)| *l == s.new_project.language) {
        s.new_project.language = None;
    }
    let lang_rows = language_items(&sections, &s.new_project.language);
    s.m_new_project_languages
        .set(lang_rows, |m| app.set_new_project_languages(m));

    let search_active = !needle.is_empty();
    let language = s.new_project.language.clone();
    let filtered: Vec<kernel::templates::ProjectTemplate> = editor
        .templates
        .list()
        .into_iter()
        .filter(|t| {
            let text_hit = !search_active
                || t.id.contains(&needle)
                || t.name.to_lowercase().contains(&needle)
                || t.category.to_lowercase().contains(&needle)
                || t.description.to_lowercase().contains(&needle)
                || t.language.to_lowercase().contains(&needle);
            let lang_hit = search_active
                || match &language {
                    None => true,
                    Some(lang) => t.language == *lang,
                };
            text_hit && lang_hit
        })
        .cloned()
        .collect();

    if s.new_project
        .filtered
        .iter()
        .ne(filtered.iter().map(|t| &t.id))
    {
        s.new_project.filtered = filtered.iter().map(|t| t.id.clone()).collect();
    }
    let selected = s.new_project.selected.min(filtered.len().saturating_sub(1));
    s.new_project.selected = selected;

    let selected_template = filtered.get(selected);
    let selected_id = selected_template.map(|t| t.id.clone());

    // Only rebuild the Slint variable model when the selected template
    // changes; replacing the model on every sync tick or keystroke would
    // recreate the child widgets and drop keyboard focus / open popups.
    if s.new_project.vars_template_id != selected_id {
        s.new_project.vars_template_id = selected_id;
        s.new_project.vars = selected_template.map(build_var_values).unwrap_or_default();
        let vars = build_template_vars(selected_template, &s.new_project.vars);
        app.set_new_project_vars(slint::ModelRc::new(slint::VecModel::from(vars)));
    }

    let (can_create, reason) = match selected_template {
        None => (false, "Select a template".to_string()),
        Some(_) => validate(&name, &dest, &s.new_project.vars),
    };

    let generating = editor.integrations.template_jobs.is_generating();
    let reason = if generating { String::new() } else { reason };

    let items: Vec<TemplateItem> = filtered
        .iter()
        .enumerate()
        .map(|(i, t)| template_item(t, i == selected))
        .collect();
    s.m_new_project_templates
        .set(items, |m| app.set_new_project_templates(m));

    let mut detail = selected_template
        .map(|t| template_item(t, true))
        .unwrap_or_else(empty_item);
    if let Some(t) = selected_template
        && let Some(id) = t.toolchain.as_deref()
    {
        detail.toolchain_status =
            toolchain_status(editor, &mut s.new_project.availability, id).into();
    }
    app.set_new_project_detail(detail);

    let can_create = can_create && !generating;
    s.new_project.can_create = can_create;
    app.set_new_project_can_create(can_create);
    let (name_invalid, dest_invalid) = field_errors(&name, &dest);
    app.set_new_project_name_invalid(name_invalid);
    app.set_new_project_dest_invalid(dest_invalid);
    app.set_new_project_create_reason(reason.into());
    app.set_new_project_note(s.new_project.note.clone().into());
    app.set_new_project_generating(generating);

    lifecycle::resolve_generation(&mut s.new_project, &mut editor.integrations.template_jobs);
}
