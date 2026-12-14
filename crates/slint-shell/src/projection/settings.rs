//! Settings page projections from the kernel option registry.

use kernel::state::Editor;
use kernel::state::options::{OPTION_SPECS, OptionCategory, OptionKind};
use kernel::state::plugin_marketplace::PluginMarketplaceState;
use slint::{ModelRc, SharedString, VecModel};

use crate::{CatalogPluginRow, KeybindRow, PluginRow, SettingsRow};

/// Active keybindings across all layers, filtered by `query` (case-insensitive
/// substring match on layer, chord, or command name).
pub fn keybinding_rows(ed: &Editor, query: &str) -> Vec<KeybindRow> {
    let q = query.trim().to_lowercase();
    let mut rows: Vec<(String, String, String)> = Vec::new();
    for (layer, pairs) in ed.keymaps.list_all() {
        for (key, command) in pairs {
            if !q.is_empty()
                && !layer.to_lowercase().contains(&q)
                && !key.to_lowercase().contains(&q)
                && !command.to_lowercase().contains(&q)
            {
                continue;
            }
            rows.push((layer.clone(), key, command));
        }
    }
    rows.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.1.cmp(&b.1))
    });
    rows.into_iter()
        .map(|(layer, key, command)| KeybindRow {
            layer: layer.into(),
            key: key.into(),
            command: command.into(),
        })
        .collect()
}

/// Theme picker choices as `(label, id)` pairs, family-grouped: the
/// editor's own magma family leads, the plugin families follow
/// alphabetically, and within a family the registration order stands
/// (authored dark→light).  Labels are what the picker shows; ids are what
/// the option stores.
pub fn theme_choices(ed: &Editor) -> Vec<(String, String)> {
    let mut owners: Vec<String> = ed
        .themes
        .list()
        .iter()
        .map(|d| d.owner.clone().unwrap_or_default())
        .collect();
    owners.sort();
    owners.dedup();
    if let Some(pos) = owners.iter().position(|o| o == "magma") {
        let magma = owners.remove(pos);
        owners.insert(0, magma);
    }
    let mut out = Vec::new();
    for owner in owners {
        for def in ed
            .themes
            .list()
            .iter()
            .filter(|d| d.owner.clone().unwrap_or_default() == owner)
        {
            out.push((def.label.clone(), def.name.clone()));
        }
    }
    out
}

/// Registry-backed rows for one settings page.  The Agent and Plugins pages
/// select by name prefix rather than registry category.
pub fn settings_rows(ed: &Editor, category: i32, filter: &str) -> Vec<SettingsRow> {
    let filter = filter.trim().to_lowercase();
    let want = |name: &str, desc: &str| {
        filter.is_empty()
            || name.to_lowercase().contains(&filter)
            || desc.to_lowercase().contains(&filter)
    };

    let theme_pairs = theme_choices(ed);
    let from_spec = |spec: &kernel::state::options::OptionSpec| {
        let value = kernel::state::options::effective(ed, spec);
        let int_value: i32 = value.parse().unwrap_or(0);
        // The theme picker's choices come from the theme registry at
        // runtime — labels displayed, ids written back — and its value
        // reads as the resolved label.  Every other enum keeps the static
        // spec choices, where choice == value.
        let (labels, values): (Vec<String>, Vec<String>) =
            if spec.name == "gui-theme" && !theme_pairs.is_empty() {
                (
                    theme_pairs.iter().map(|(l, _)| l.clone()).collect(),
                    theme_pairs.iter().map(|(_, id)| id.clone()).collect(),
                )
            } else {
                (
                    spec.choices.iter().map(|c| c.to_string()).collect(),
                    Vec::new(),
                )
            };
        let display = if spec.name == "gui-theme" && !values.is_empty() {
            ed.themes
                .resolve(&value)
                .map(|d| d.label.clone())
                .unwrap_or_else(|| value.clone())
        } else {
            value.clone()
        };
        SettingsRow {
            // Users read labels; the registry key stays available (meta row,
            // scripts) and is what the controls write back to.
            name: spec.label.into(),
            key: spec.name.into(),
            description: spec.description.into(),
            kind: match spec.kind {
                OptionKind::Bool => "bool",
                OptionKind::Int => "int",
                OptionKind::Enum => "enum",
                OptionKind::Str => "str",
            }
            .into(),
            value: display.into(),
            int_value,
            choices: ModelRc::new(VecModel::from(
                labels
                    .iter()
                    .map(|c| SharedString::from(c.as_str()))
                    .collect::<Vec<_>>(),
            )),
            choice_values: ModelRc::new(VecModel::from(
                values
                    .iter()
                    .map(|c| SharedString::from(c.as_str()))
                    .collect::<Vec<_>>(),
            )),
            modified: ed.options.contains_key(spec.name),
        }
    };

    let mut rows: Vec<SettingsRow> = Vec::new();
    match category {
        // Appearance and Editing add their font rows directly in the view.
        0 => {
            rows.extend(
                OPTION_SPECS
                    .iter()
                    .filter(|s| s.category == OptionCategory::Appearance)
                    .map(from_spec),
            );
        }
        1 => {
            rows.extend(
                OPTION_SPECS
                    .iter()
                    .filter(|s| s.category == OptionCategory::Editing)
                    .map(from_spec),
            );
        }
        // Plugins options live on the Plugins page, `agent.*` on the Agent
        // page; `plugins-disabled` is backed by the per-plugin toggles and
        // shown as a raw row nowhere.
        2 => {
            rows.extend(
                OPTION_SPECS
                    .iter()
                    .filter(|s| {
                        s.category == OptionCategory::Behavior
                            && !s.name.starts_with("agent.")
                            && !s.name.starts_with("plugins-")
                    })
                    .map(from_spec),
            );
        }
        3 => {
            rows.extend(
                OPTION_SPECS
                    .iter()
                    .filter(|s| s.name.starts_with("plugins-") && s.name != "plugins-disabled")
                    .map(from_spec),
            );
        }
        4 => {
            rows.extend(
                OPTION_SPECS
                    .iter()
                    .filter(|s| s.name.starts_with("agent."))
                    .map(from_spec),
            );
        }
        _ => {}
    }
    rows.retain(|r| {
        want(r.name.as_str(), r.description.as_str())
            || (!r.key.is_empty() && want(r.key.as_str(), ""))
    });
    rows
}

/// One row per registered plugin for the Plugins page.  `enabled` mirrors
/// the `plugins-disabled` option — the toggle writes it, startup reads it.
pub fn plugin_rows(ed: &Editor, filter: &str) -> Vec<PluginRow> {
    let disabled = disabled_plugins(ed);
    let q = filter.trim().to_lowercase();
    ed.plugin_registry
        .list()
        .iter()
        .filter(|p| {
            q.is_empty()
                || p.name.to_lowercase().contains(&q)
                || p.description
                    .as_deref()
                    .is_some_and(|d| d.to_lowercase().contains(&q))
                || p.tags.iter().any(|t| t.to_lowercase().contains(&q))
                || p.languages.iter().any(|l| l.to_lowercase().contains(&q))
        })
        .map(|p| PluginRow {
            name: p.name.clone().into(),
            version: p.version.clone().into(),
            entry: p.entry_point.clone().into(),
            loaded: p.loaded,
            enabled: !disabled.iter().any(|n| n == &p.name),
            capabilities: ed
                .extension_registry
                .get(&p.name)
                .map(|m| {
                    m.capabilities
                        .iter()
                        .map(|c| c.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default()
                .into(),
            description: p.description.clone().unwrap_or_default().into(),
            can_update: PluginMarketplaceState::is_git_repo(&p.root),
            can_uninstall: PluginMarketplaceState::is_removable_path(&p.root, &ed.options),
            busy_text: ed
                .plugin_marketplace
                .busy
                .get(&p.name)
                .cloned()
                .unwrap_or_default()
                .into(),
        })
        .collect()
}

/// Marketplace catalog rows filtered by search query and category.
pub fn catalog_plugin_rows(ed: &Editor, filter: &str, category: &str) -> Vec<CatalogPluginRow> {
    let q = filter.trim().to_lowercase();
    let cat = category.trim().to_lowercase();
    ed.plugin_marketplace
        .entries
        .iter()
        .filter(|e| {
            let cat_ok = cat.is_empty() || cat == "all" || e.category.eq_ignore_ascii_case(&cat);
            let q_ok = q.is_empty()
                || e.name.to_lowercase().contains(&q)
                || e.description.to_lowercase().contains(&q)
                || e.author.to_lowercase().contains(&q)
                || e.tags.iter().any(|t| t.to_lowercase().contains(&q))
                || e.languages.iter().any(|l| l.to_lowercase().contains(&q))
                || e.extensions.iter().any(|x| x.to_lowercase().contains(&q));
            cat_ok && q_ok
        })
        .map(|e| CatalogPluginRow {
            name: e.name.clone().into(),
            version: e.version.clone().into(),
            description: e.description.clone().into(),
            category: e.category.clone().into(),
            author: e.author.clone().into(),
            repo: e.repo.clone().into(),
            tags: e.tags.join(", ").into(),
            capabilities: e.capabilities.join(", ").into(),
            installed: ed.plugin_registry.get(&e.name).is_some(),
            busy_text: ed
                .plugin_marketplace
                .busy
                .get(&e.name)
                .cloned()
                .unwrap_or_default()
                .into(),
        })
        .collect()
}

/// The comma-separated `plugins-disabled` option, parsed.
pub fn disabled_plugins(ed: &Editor) -> Vec<String> {
    ed.options
        .get("plugins-disabled")
        .map(|v| {
            v.split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::state::themes::{ThemeDef, ThemeMode};

    fn editor_with(entries: &[(&str, &str, ThemeMode)]) -> Editor {
        let mut ed = Editor::new(Box::new(kernel::storage::disk::DiskFileSystem::new()));
        for (name, owner, mode) in entries {
            ed.themes
                .register(ThemeDef {
                    name: name.to_string(),
                    label: name.replace('-', " "),
                    mode: *mode,
                    aliases: Vec::new(),
                    palette: kernel::state::themes::Palette {
                        chrome: (0, 0, 0),
                        surface_panel: (0, 0, 0),
                        surface: (0, 0, 0),
                        fill_muted: (0, 0, 0),
                        fill: (0, 0, 0),
                        fill_strong: (0, 0, 0),
                        text_faint: (0, 0, 0),
                        text_muted: (0, 0, 0),
                        text_secondary: (0, 0, 0),
                        text_primary: (0, 0, 0),
                        accent: (0, 0, 0),
                        danger: (0, 0, 0),
                        success: (0, 0, 0),
                        accent_muted: (0, 0, 0),
                        warning: (0, 0, 0),
                        border: (0, 0, 0),
                        tab_active: (0, 0, 0),
                        tab_hover: (0, 0, 0),
                        selection: (0, 0, 0),
                        syntax: kernel::state::themes::Syntax {
                            keyword: (0, 0, 0),
                            string: (0, 0, 0),
                            comment: (0, 0, 0),
                            type_: (0, 0, 0),
                            function: (0, 0, 0),
                            variable: (0, 0, 0),
                            constant: (0, 0, 0),
                            operator: (0, 0, 0),
                            punctuation: (0, 0, 0),
                            error: (0, 0, 0),
                            warning: (0, 0, 0),
                        },
                        terminal: kernel::state::themes::TerminalPalette {
                            fg: (0, 0, 0),
                            bg: (0, 0, 0),
                            cursor: (0, 0, 0),
                            ansi: [(0, 0, 0); 16],
                        },
                    },
                    owner: Some(owner.to_string()),
                })
                .unwrap();
        }
        ed
    }

    #[test]
    fn theme_choices_lead_with_magma_then_group_by_family() {
        // Registered deliberately out of family order; within a family the
        // registration order (authored dark→light) stands.
        let ed = editor_with(&[
            ("tokyo-night", "tokyo-night", ThemeMode::Dark),
            ("ayu-dark", "ayu", ThemeMode::Dark),
            ("magma-dark", "magma", ThemeMode::Dark),
            ("magma-light", "magma", ThemeMode::Light),
            ("ayu-light", "ayu", ThemeMode::Light),
        ]);
        let pairs = theme_choices(&ed);
        let ids: Vec<&str> = pairs.iter().map(|(_, id)| id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "magma-dark",
                "magma-light",
                "ayu-dark",
                "ayu-light",
                "tokyo-night"
            ]
        );
        let labels: Vec<&str> = pairs.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels[0], "magma dark");
    }

    #[test]
    fn theme_choices_are_empty_without_registered_themes() {
        let ed = Editor::new(Box::new(kernel::storage::disk::DiskFileSystem::new()));
        assert!(theme_choices(&ed).is_empty());
    }
}
