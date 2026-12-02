//! Janet API for the Plugin System.
//!
//! A plugin is an installed extension: an on-disk directory with a
//! manifest (registered here), an entry script, declared dependencies,
//! and the languages it serves.  Registering also installs the
//! extension manifest, so the capabilities a plugin declares in its
//! manifest gate every privileged call its handlers make later.
//!
//! Registered C functions:
//!   (plugin/register name version root entry deps langs caps) → :ok
//!   (plugin/load name)    → :ok or :error
//!   (plugin/list)         → array of tables
//!   (plugin/status name)  → table or nil

use super::conv;
use super::jtable;
use super::with_editor;
use evil_janet::*;
use kernel::event::keys;
use kernel::event::payload::{
    LanguageUnregisteredPayload, PluginLoadedPayload, PluginRegisteredPayload,
};
use kernel::extension::{Capability, ExtensionManifest, PluginRecord, PluginRuntime};

use super::extension_api::{ExecContext, current_caller, with_context};

// ── C functions ──────────────────────────────────────────────────────────────

/// `(plugin/register name version root entry deps langs caps)` → `:ok`
/// `(plugin/register spec-table)` → `:ok`
///
/// Register a plugin.  The positional form takes the core fields; the
/// table form is what `plugin/define` passes and carries the rest:
/// `{:name :version :root :entry :deps :languages :capabilities
///   :description :author :homepage :tags}`.  Either way the registration
/// installs the extension manifest, so the declared capabilities gate
/// this plugin's handlers at invocation time.
unsafe extern "C-unwind" fn c_plugin_register(argc: i32, argv: *mut Janet) -> Janet {
    if !matches!(current_caller(), kernel::plugin_host::PluginCaller::Core) {
        conv::signal_err("plugin/register: only Core context may register plugins");
    }
    with_editor(|ed| unsafe {
        let (
            name,
            version,
            root,
            entry,
            deps,
            langs,
            caps,
            description,
            author,
            homepage,
            tags,
            core,
            runtime,
        ) = if argc >= 1 && jtable::is_spec(*argv.add(0)) {
            let spec = *argv.add(0);
            let get_arr =
                |key: &str| -> Vec<String> { jtable::get_str_array(spec, key).unwrap_or_default() };
            let get_str = |key: &str| -> Option<String> {
                jtable::get_str(spec, key).filter(|s| !s.is_empty())
            };
            let runtime = match get_str("command") {
                Some(command) => PluginRuntime::Subprocess {
                    command,
                    args: get_arr("args"),
                },
                None => PluginRuntime::InProcessJanet,
            };
            (
                get_str("name")
                    .unwrap_or_else(|| conv::signal_err("plugin/register: :name required")),
                get_str("version").unwrap_or_else(|| "0.0.0".to_string()),
                get_str("root").unwrap_or_default(),
                get_str("entry").unwrap_or_else(|| "main.janet".to_string()),
                get_arr("deps"),
                get_arr("languages"),
                get_arr("capabilities")
                    .iter()
                    .filter_map(|s| Capability::from_str(s))
                    .collect::<Vec<Capability>>(),
                get_str("description"),
                get_str("author"),
                get_str("homepage"),
                get_arr("tags"),
                jtable::get_bool(spec, "core").unwrap_or(false),
                runtime,
            )
        } else {
            if argc < 4 {
                conv::signal_err("plugin/register: name version root entry required");
            }
            let name = conv::get_str(argc, argv, 0)
                .unwrap_or_else(|| conv::signal_err("plugin/register: name must be a string"));
            (
                name,
                conv::get_str(argc, argv, 1).unwrap_or_else(|| "0.0.0".to_string()),
                conv::get_str(argc, argv, 2).unwrap_or_default(),
                conv::get_str(argc, argv, 3).unwrap_or_default(),
                conv::get_str_array(argc, argv, 4).unwrap_or_default(),
                conv::get_str_array(argc, argv, 5).unwrap_or_default(),
                conv::get_str_array(argc, argv, 6)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|s| Capability::from_str(s))
                    .collect(),
                None,
                None,
                None,
                Vec::new(),
                false,
                PluginRuntime::InProcessJanet,
            )
        };

        let manifest = ExtensionManifest::new(name.clone(), version.clone(), caps, entry.clone());
        ed.extension_registry.register(manifest);

        let record = PluginRecord {
            name: name.clone(),
            version: version.clone(),
            root,
            entry_point: entry,
            dependencies: deps,
            languages: langs,
            loaded: false,
            description,
            author,
            homepage,
            tags,
            core,
            runtime,
        };
        ed.plugin_registry.register(record);
        ed.events.emit_typed(
            keys::events::PLUGIN_REGISTERED,
            PluginRegisteredPayload { name, version },
        );
        conv::keyword("ok")
    })
}

/// Evaluate `source` in the core environment, extracting the Janet error
/// value on failure — janet_dostring leaves it in the out parameter, where
/// the generic `eval_result` discards it.  `janet_dostring` runs in a fresh
/// fiber that does not inherit the caller's dynamic bindings, so
/// `:magma/plugin-dir` is bound on the same first line to preserve line numbers.
const DEFAULT_PLUGIN_LOAD_BUDGET_MS: u64 = 2_000;

unsafe fn eval_entry(
    source: &str,
    root: &str,
    budget: std::time::Duration,
) -> Result<(), String> {
    unsafe {
        let escaped_root = root.replace('\\', "\\\\").replace('"', "\\\"");
        let wrapped = format!(r#"(setdyn :magma/plugin-dir "{escaped_root}") {source}"#);
        let c_name = std::ffi::CString::new("plugin-entry").map_err(|e| e.to_string())?;
        let c_source = std::ffi::CString::new(wrapped).map_err(|e| e.to_string())?;
        let mut result = std::mem::MaybeUninit::<Janet>::zeroed();
        let guard = super::watchdog::ExecutionBudgetGuard::arm(budget);
        let status = janet_dostring(
            janet_core_env(std::ptr::null_mut()),
            c_source.as_ptr(),
            c_name.as_ptr(),
            result.as_mut_ptr(),
        );
        let timed_out = guard.was_interrupted();
        drop(guard);
        if timed_out {
            return Err(format!(
                "plugin entry exceeded {}ms execution budget",
                budget.as_millis()
            ));
        }
        if status == 0 {
            return Ok(());
        }
        let v = result.assume_init();
        let desc = janet_description(v);
        if desc.is_null() {
            Err("Janet error in plugin entry".to_string())
        } else {
            let cstr = std::ffi::CStr::from_ptr(desc as *const std::ffi::c_char);
            Err(cstr.to_string_lossy().into_owned())
        }
    }
}

/// `(plugin/load name)` → `:ok` or `:error`
///
/// Evaluate the plugin's entry file with the plugin's capability context
/// active: every handler and command it registers carries those
/// capabilities at invocation time.  A `main.jimage` entry routes to
/// `plugin/load-image` inside the same context window.  Dependency
/// resolution happens before this is reached (Janet side).
unsafe extern "C-unwind" fn c_plugin_load(argc: i32, argv: *mut Janet) -> Janet {
    let name = match unsafe { conv::get_str(argc, argv, 0) } {
        Some(s) => s,
        None => conv::signal_err("plugin/load: name string required"),
    };

    // Phase 1: inspect registry (and handle subprocess plugins) under `with_editor`,
    // then drop the `&mut Editor` borrow BEFORE evaluating Janet plugin code.
    enum LoadPlan {
        Done(Janet),
        InProcess {
            root: String,
            entry: String,
            languages: Vec<String>,
            budget_ms: u64,
        },
    }

    let mut plan = LoadPlan::Done(conv::keyword("error"));
    with_editor(|ed| {
        let budget_ms = ed
            .options
            .get("plugin-load-budget-ms")
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|&ms| ms > 0)
            .unwrap_or(DEFAULT_PLUGIN_LOAD_BUDGET_MS);
        let (root, entry, languages, runtime) = match ed.plugin_registry.get(&name) {
            Some(p) => (
                p.root.clone(),
                p.entry_point.clone(),
                p.languages.clone(),
                p.runtime.clone(),
            ),
            None => return conv::nil(),
        };
        if let PluginRuntime::Subprocess { command, args } = runtime {
            let Some(bg) = ed.background.clone() else {
                ed.show_message(
                    kernel::state::MessageKind::Error,
                    format!("plugin {name}: background runtime unavailable for subprocess host"),
                );
                plan = LoadPlan::Done(conv::keyword("error"));
                return conv::nil();
            };
            let caps = ed
                .extension_registry
                .get(&name)
                .map(|m| m.capabilities.clone())
                .unwrap_or_default();
            let workdir = (!root.is_empty()).then(|| std::path::Path::new(&root));
            plan = match ed
                .plugin_ipc_mut()
                .spawn(name.clone(), &command, &args, workdir, caps, &bg)
            {
                Ok(()) => {
                    if let Some(record) = ed.plugin_registry.get_mut(&name) {
                        record.loaded = true;
                    }
                    ed.events.emit_typed(
                        keys::events::PLUGIN_LOADED,
                        PluginLoadedPayload { name: name.clone() },
                    );
                    LoadPlan::Done(conv::keyword("ok"))
                }
                Err(e) => {
                    ed.show_message(kernel::state::MessageKind::Error, e);
                    LoadPlan::Done(conv::keyword("error"))
                }
            };
            return conv::nil();
        }
        plan = LoadPlan::InProcess {
            root,
            entry,
            languages,
            budget_ms,
        };
        conv::nil()
    });

    let LoadPlan::InProcess {
        root,
        entry,
        languages,
        budget_ms,
    } = plan
    else {
        let LoadPlan::Done(res) = plan else {
            unreachable!()
        };
        return res;
    };

    // Phase 2: ensure deferred builtins plugins depend on are loaded, then
    // evaluate plugin entry with NO `&mut Editor` borrow held.
    super::lazy_builtins::ensure_loaded("formatter");
    super::lazy_builtins::ensure_loaded("frameworks");
    let budget = std::time::Duration::from_millis(budget_ms);
    let path = std::path::Path::new(&root).join(&entry);
    let result = match std::fs::read(&path) {
        Err(e) => Err(format!("cannot read {entry}: {e}")),
        Ok(bytes) if bytes.starts_with(b"MGIMG1") => {
            super::lazy_builtins::ensure_loaded("plugin_images");
            let shown = path
                .display()
                .to_string()
                .replace('\\', "\\\\")
                .replace('"', "\\\"");
            let prep = with_context(ExecContext::Core, || unsafe {
                eval_entry(
                    &format!(r#"(plugin/prepare-image "{shown}")"#),
                    &root,
                    budget,
                )
            });
            match prep {
                Ok(()) => with_context(ExecContext::Extension(name.clone()), || unsafe {
                    eval_entry("(plugin/run-prepared-image)", &root, budget)
                }),
                Err(e) => Err(e),
            }
        }
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(source) => with_context(ExecContext::Extension(name.clone()), || unsafe {
                eval_entry(&source, &root, budget)
            }),
            Err(e) => {
                logging::error!("plugin_api.rs:140: {e}");
                Err(format!("{entry} is neither source nor an image"))
            }
        },
    };

    // Phase 3: record load result on `Editor`.
    with_editor(|ed| match result {
        Ok(()) => {
            if let Some(record) = ed.plugin_registry.get_mut(&name) {
                record.loaded = true;
            }
            for lang in &languages {
                if ed.language_registry.get(lang).is_some() {
                    ed.language_registry.mark_loaded(lang);
                }
            }
            ed.events
                .emit_typed(keys::events::PLUGIN_LOADED, PluginLoadedPayload { name });
            conv::keyword("ok")
        }
        Err(e) => {
            ed.show_message(
                kernel::state::MessageKind::Error,
                format!("plugin {name} failed to load: {e}"),
            );
            conv::keyword("error")
        }
    })
}

/// `(plugin/unload name)` → `:ok` or `:error`
///
/// Unload a plugin: its languages, project templates, and toolchains are
/// removed; every script-level registration its entry made (commands,
/// event subscriptions, keymap bindings — recorded in the contribution
/// journal at registration time) is removed with it; each language's
/// `language-unregistered` event fires so Janet-side per-language tables
/// clean up; and `plugin-unloaded` fires last.
unsafe extern "C-unwind" fn c_plugin_unload(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| {
        let Some(name) = (unsafe { conv::get_str(argc, argv, 0) }) else {
            return conv::keyword("error");
        };
        let Some(record) = ed.plugin_registry.get(&name) else {
            ed.show_message(
                kernel::state::MessageKind::Error,
                format!("plugin not registered: {name}"),
            );
            return conv::keyword("error");
        };
        if !record.loaded {
            return conv::keyword("ok");
        }
        ed.plugin_ipc_mut().stop(&name);
        ed.tool_windows.unregister_by_owner(&name);
        ed.extension_registry.unregister(&name);
        let owned: Vec<String> = ed
            .language_registry
            .list()
            .into_iter()
            .filter(|l| l.owner.as_deref() == Some(name.as_str()))
            .map(|l| l.name.clone())
            .collect();
        let langs_removed = ed.language_registry.remove_owner(&name);
        let templates_removed = ed.templates.remove_owner(&name);
        let toolchains_removed = ed.toolchains.remove_owner(&name);
        let themes_removed = ed.themes.remove_owner(&name);
        if let Some(record) = ed.plugin_registry.get_mut(&name) {
            record.loaded = false;
        }
        // Script-level teardown: what the entry registered, and only that.
        let mut commands = 0usize;
        let mut events = 0usize;
        let mut keymaps = 0usize;
        let mut snippets_removed_total = 0usize;
        let mut sources = 0usize;
        for contribution in ed.plugin_contributions.take(&name) {
            match contribution {
                kernel::state::contributions::Contribution::Command(cmd) => {
                    if ed.commands.unregister(&cmd) {
                        commands += 1;
                    }
                }
                kernel::state::contributions::Contribution::Event { subscription, .. } => {
                    ed.events.off(subscription);
                    super::event_api::release_handler(subscription);
                    events += 1;
                }
                kernel::state::contributions::Contribution::Keymap { layer, key } => {
                    match layer.as_deref() {
                        Some(l) => ed.keymaps.unset_layer(l, &key),
                        None => ed.keymaps.unset(&key),
                    }
                    keymaps += 1;
                }
                kernel::state::contributions::Contribution::PickerSource(id) => {
                    if ed.picker_sources.remove(&id) {
                        sources += 1;
                    }
                }
                kernel::state::contributions::Contribution::ToolWindow(id) => {
                    ed.tool_windows.unregister(&id);
                }
            }
        }
        // Per-language events let Janet-side registries (mode maps,
        // formatter and LSP specs) drop the language's entries.
        for lang in owned {
            let snippets_removed = ed.snippet.registry.remove_language(&lang);
            snippets_removed_total += snippets_removed;
            ed.events.emit_typed(
                keys::events::LANGUAGE_UNREGISTERED,
                LanguageUnregisteredPayload { name: lang },
            );
        }
        info!(
            "plugin unloaded: {name} ({} languages, {} templates, {} toolchains, {} themes, {} commands, {} handlers, {} keybindings, {} snippets, {} picker sources)",
            langs_removed,
            templates_removed,
            toolchains_removed,
            themes_removed,
            commands,
            events,
            keymaps,
            snippets_removed_total,
            sources
        );
        ed.events.emit(
            kernel::event::keys::events::PLUGIN_UNLOADED,
            [("name".to_string(), name)].into_iter().collect(),
        );
        conv::keyword("ok")
    })
}

// ── Registration ─────────────────────────────────────────────────────────────

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"plugin/register".as_ptr() as *const _,
            cfun: Some(
                c_plugin_register as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Register a plugin: name version root entry deps langs capabilities"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"plugin/load".as_ptr() as *const _,
            cfun: Some(c_plugin_load as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Evaluate a plugin's entry script under its capability context; :ok or :error"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"plugin/unload".as_ptr() as *const _,
            cfun: Some(c_plugin_unload as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Unload a plugin: remove its languages/templates/toolchains, mark it not loaded, emit plugin-unloaded"
                .as_ptr() as *const _,
        },
    ]
}
