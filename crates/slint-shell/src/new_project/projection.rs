//! Pure projection helpers for the New Project wizard — language rail
//! sections, display labels, template items, and variable models.

use std::collections::HashMap;

use kernel::templates::{InputKind, ProjectTemplate};

use super::validation::VarValue;
use crate::{LanguageItem, TemplateItem, TemplateVar};

/// `(None, total)` for "All", followed by `(Some(raw_lang), count)` sorted
/// alphabetically with empty-language ("General") last.
pub(super) fn language_sections(editor: &kernel::state::Editor) -> Vec<(Option<String>, usize)> {
    let all = editor.templates.list();
    if all.is_empty() {
        return Vec::new();
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    for t in &all {
        *counts.entry(t.language.clone()).or_insert(0) += 1;
    }
    let mut langs: Vec<(String, usize)> = counts.into_iter().collect();
    langs.sort_by(|a, b| (a.0.is_empty(), &a.0).cmp(&(b.0.is_empty(), &b.0)));

    let mut out = Vec::with_capacity(langs.len() + 1);
    out.push((None, all.len()));
    for (lang, count) in langs {
        out.push((Some(lang), count));
    }
    out
}

pub(super) fn language_items(
    sections: &[(Option<String>, usize)],
    selected: &Option<String>,
) -> Vec<LanguageItem> {
    sections
        .iter()
        .map(|(lang, count)| LanguageItem {
            id: lang.as_deref().unwrap_or("all").into(),
            label: language_display(lang.as_deref()).into(),
            count: *count as i32,
            selected: lang == selected,
        })
        .collect()
}

pub(super) fn language_display(raw: Option<&str>) -> String {
    match raw {
        None => "All".into(),
        Some("") => "General".into(),
        Some("cpp") => "C++".into(),
        Some("javascript") => "JavaScript".into(),
        Some("typescript") => "TypeScript".into(),
        Some(other) => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

pub(super) fn format_var_label(key: &str) -> String {
    key.split('_')
        .filter(|w| !w.is_empty())
        .map(|word| match word {
            "cpp" => "C++".to_string(),
            "c" => "C".to_string(),
            "go" => "Go".to_string(),
            "id" => "ID".to_string(),
            "url" => "URL".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Build the wizard's editable variable list for `template`, omitting
/// `project_name` because the top Project Name field owns it and
/// `kernel::templates::generate` populates `project_name` from that field.
pub(super) fn build_var_values(template: &ProjectTemplate) -> Vec<VarValue> {
    template
        .variables
        .iter()
        .filter(|input| input.key != "project_name")
        .map(|input| VarValue {
            key: input.key.clone(),
            kind: match input.kind {
                InputKind::Text => "text".to_string(),
                InputKind::ProjectName => "project-name".to_string(),
                InputKind::Choice(_) => "choice".to_string(),
                InputKind::Boolean => "boolean".to_string(),
            },
            value: input.default.clone().unwrap_or_default(),
            description: input.description.clone(),
            required: input.required,
        })
        .collect()
}

pub(super) fn build_template_vars(
    template: Option<&ProjectTemplate>,
    vars: &[VarValue],
) -> Vec<TemplateVar> {
    vars.iter()
        .map(|v| TemplateVar {
            key: v.key.clone().into(),
            label: format_var_label(&v.key).into(),
            description: v.description.clone().into(),
            kind: v.kind.clone().into(),
            value: v.value.clone().into(),
            choices: match template.and_then(|t| t.variables.iter().find(|i| i.key == v.key)) {
                Some(input) => match &input.kind {
                    InputKind::Choice(c) => {
                        slint::ModelRc::from(std::rc::Rc::new(slint::VecModel::from(
                            c.iter()
                                .map(|x| slint::SharedString::from(x.as_str()))
                                .collect::<Vec<_>>(),
                        )))
                    }
                    _ => slint::ModelRc::default(),
                },
                None => slint::ModelRc::default(),
            },
            required: v.required,
        })
        .collect()
}

pub(super) fn template_item(t: &ProjectTemplate, selected: bool) -> TemplateItem {
    TemplateItem {
        id: t.id.clone().into(),
        name: t.name.clone().into(),
        description: t.description.clone().into(),
        category: t.category.clone().into(),
        language: t.language.clone().into(),
        plugin: t.owner.clone().into(),
        toolchain: t.toolchain.clone().unwrap_or_default().into(),
        toolchain_status: "".into(),
        file_count: t.file_count as i32,
        selected,
    }
}

pub(super) fn empty_item() -> TemplateItem {
    TemplateItem {
        id: "".into(),
        name: "".into(),
        description: "".into(),
        category: "".into(),
        language: "".into(),
        plugin: "".into(),
        toolchain: "".into(),
        toolchain_status: "".into(),
        file_count: 0,
        selected: false,
    }
}

/// Missing-toolchain message for a declared toolchain id, cached per id.
/// Detection is deliberately separate from execution: a template stays
/// creatable, the warning explains what the user is missing.
pub(super) fn toolchain_status(
    editor: &mut kernel::state::Editor,
    cache: &mut HashMap<String, String>,
    id: &str,
) -> String {
    if let Some(cached) = cache.get(id) {
        return cached.clone();
    }
    let message = match editor.toolchains.get(id).cloned() {
        None => format!("toolchain {id} is not registered"),
        Some(tc) => match tc.actions.iter().next() {
            None => String::new(),
            Some((_, action)) => {
                if kernel::project::toolchain::find(&action.program).is_some() {
                    String::new()
                } else {
                    format!(
                        "{} is not installed — the project can still be created, but build, test, and run will not work until it is",
                        action.program
                    )
                }
            }
        },
    };
    cache.insert(id.to_string(), message.clone());
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::templates::TemplateInput;
    use std::path::PathBuf;

    #[test]
    fn build_var_values_omits_project_name() {
        let tpl = ProjectTemplate {
            id: "rust.binary".into(),
            name: "Binary".into(),
            description: String::new(),
            category: "application".into(),
            language: "rust".into(),
            source: PathBuf::from("/tmp"),
            variables: vec![
                TemplateInput {
                    key: "project_name".into(),
                    kind: InputKind::ProjectName,
                    required: true,
                    default: None,
                    description: "Crate name".into(),
                },
                TemplateInput {
                    key: "edition".into(),
                    kind: InputKind::Choice(vec!["2021".into(), "2024".into()]),
                    required: false,
                    default: Some("2024".into()),
                    description: "Rust edition".into(),
                },
            ],
            toolchain: None,
            file_count: 2,
            owner: "rust".into(),
        };
        let vars = build_var_values(&tpl);
        assert_eq!(vars.len(), 1);
        assert_eq!(vars[0].key, "edition");
        assert_eq!(vars[0].value, "2024");
    }

    #[test]
    fn format_var_label_title_cases_words() {
        assert_eq!(format_var_label("edition"), "Edition");
        assert_eq!(format_var_label("go_version"), "Go Version");
        assert_eq!(format_var_label("cpp_standard"), "C++ Standard");
        assert_eq!(format_var_label("module_path"), "Module Path");
    }

    #[test]
    fn language_display_formats_known_names() {
        assert_eq!(language_display(None), "All");
        assert_eq!(language_display(Some("")), "General");
        assert_eq!(language_display(Some("cpp")), "C++");
        assert_eq!(language_display(Some("typescript")), "TypeScript");
        assert_eq!(language_display(Some("rust")), "Rust");
    }
}
