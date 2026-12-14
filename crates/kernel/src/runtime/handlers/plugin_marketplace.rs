//! Foreground completion handler for plugin marketplace background work.

use std::collections::HashMap;

use crate::event::keys;
use crate::runtime::BackgroundEvent;
use crate::state::plugin_marketplace::{PluginMarketplaceEvent, escape_janet_str};
use crate::state::{Editor, MessageKind, persist};

pub(super) fn handle(ed: &mut Editor, event: BackgroundEvent) {
    if let BackgroundEvent::PluginMarketplace(ev) = event {
        apply(ed, ev);
    }
}

pub(crate) fn apply(ed: &mut Editor, event: PluginMarketplaceEvent) {
    match event {
        PluginMarketplaceEvent::RegistryLoaded { result } => {
            ed.plugin_marketplace.loading = false;
            match result {
                Ok(entries) => {
                    let count = entries.len();
                    ed.plugin_marketplace.entries = entries;
                    ed.plugin_marketplace.loaded = true;
                    ed.plugin_marketplace.error = None;
                    ed.plugin_marketplace.bump();
                    let mut data = HashMap::new();
                    data.insert(keys::keys::COUNT.into(), count.to_string());
                    ed.events.emit(keys::events::PLUGIN_REGISTRY_LOADED, data);
                }
                Err(err) => {
                    ed.plugin_marketplace.error = Some(err.clone());
                    ed.plugin_marketplace.set_status(err, true);
                }
            }
        }
        PluginMarketplaceEvent::Installed {
            key,
            root_dir,
            dest_dir,
            result,
        } => {
            ed.plugin_marketplace.busy.remove(&key);
            match result {
                Ok(()) => {
                    let root_str = escape_janet_str(&root_dir.to_string_lossy());
                    let dest_str = escape_janet_str(&dest_dir.to_string_lossy());
                    let activated = if let Some(mut rt) = ed.runtime.take() {
                        let expr = format!(
                            r#"(plugin/activate-installed "{root_str}" "{dest_str}")"#
                        );
                        let res = rt.eval_result(ed, &expr);
                        ed.runtime = Some(rt);
                        res
                    } else {
                        Ok(key.clone())
                    };
                    match activated {
                        Ok(name) => {
                            let label = name.trim().trim_matches('"').to_string();
                            let display = if label.is_empty() || label == "nil" {
                                key.clone()
                            } else {
                                label
                            };
                            ed.plugin_marketplace
                                .set_status(format!("Installed {display}"), false);
                            ed.show_message(
                                MessageKind::Info,
                                format!("Installed plugin {display}"),
                            );
                            let mut data = HashMap::new();
                            data.insert(keys::keys::NAME.into(), display);
                            data.insert(
                                keys::keys::PATH.into(),
                                dest_dir.to_string_lossy().into_owned(),
                            );
                            ed.events.emit(keys::events::PLUGIN_INSTALLED, data);
                        }
                        Err(e) => {
                            let msg = format!("Installed files, but activation failed: {e}");
                            ed.plugin_marketplace.set_status(&msg, true);
                            ed.show_message(MessageKind::Error, msg);
                        }
                    }
                }
                Err(e) => {
                    ed.plugin_marketplace.set_status(&e, true);
                    ed.show_message(MessageKind::Error, e);
                }
            }
        }
        PluginMarketplaceEvent::Updated { name, result } => {
            ed.plugin_marketplace.busy.remove(&name);
            match result {
                Ok(summary) => {
                    let was_loaded = ed.plugin_registry.is_loaded(&name);
                    if let Some(root) =
                        crate::state::plugin_marketplace::PluginMarketplaceState::user_plugins_root(
                            &ed.options,
                        )
                    {
                        let root_str = escape_janet_str(&root.to_string_lossy());
                        let name_str = escape_janet_str(&name);
                        if let Some(mut rt) = ed.runtime.take() {
                            let expr = if was_loaded {
                                format!(
                                    r#"(do (plugin/unload "{name_str}") (plugin/discover "{root_str}") (plugin/enable "{name_str}") (plugin/relight-buffers))"#
                                )
                            } else {
                                format!(r#"(plugin/discover "{root_str}")"#)
                            };
                            let _ = rt.eval_result(ed, &expr);
                            ed.runtime = Some(rt);
                        }
                    }
                    let msg = format!("Updated {name}: {summary}");
                    ed.plugin_marketplace.set_status(&msg, false);
                    ed.show_message(MessageKind::Info, msg);
                }
                Err(e) => {
                    let msg = format!("Update {name} failed: {e}");
                    ed.plugin_marketplace.set_status(&msg, true);
                    ed.show_message(MessageKind::Error, msg);
                }
            }
        }
        PluginMarketplaceEvent::Uninstalled { name, result } => {
            ed.plugin_marketplace.busy.remove(&name);
            match result {
                Ok(()) => {
                    ed.plugin_registry.unregister(&name);
                    ed.extension_registry.unregister(&name);
                    if let Some(raw) = ed.options.get("plugins-disabled").cloned() {
                        let kept: Vec<&str> = raw
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty() && *s != name)
                            .collect();
                        if kept.is_empty() {
                            ed.options.remove("plugins-disabled");
                        } else {
                            ed.options
                                .insert("plugins-disabled".into(), kept.join(","));
                        }
                        persist::save_settings(ed);
                    }
                    let msg = format!("Uninstalled {name}");
                    ed.plugin_marketplace.set_status(&msg, false);
                    ed.show_message(MessageKind::Info, msg);
                    let mut data = HashMap::new();
                    data.insert(keys::keys::NAME.into(), name);
                    ed.events.emit(keys::events::PLUGIN_UNINSTALLED, data);
                }
                Err(e) => {
                    let msg = format!("Uninstall {name} failed: {e}");
                    ed.plugin_marketplace.set_status(&msg, true);
                    ed.show_message(MessageKind::Error, msg);
                }
            }
        }
    }
}
