//! Deferred non-core Janet builtins — loaded after first paint or on first
//! demand via `(builtin/ensure name)` so cold startup only compiles the core
//! editing environment.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use evil_janet::*;

use super::conv;
use super::loader::load_builtin;

static LOADED: LazyLock<Mutex<HashSet<&'static str>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

pub const DEFERRED_BUILTINS: &[(&str, &str, &str)] = &[
    (
        "database",
        "builtins/database.janet",
        include_str!("../../../builtins/database.janet"),
    ),
    (
        "help",
        "builtins/help.janet",
        include_str!("../../../builtins/help.janet"),
    ),
    (
        "preview",
        "builtins/preview.janet",
        include_str!("../../../builtins/preview.janet"),
    ),
    (
        "design",
        "builtins/design.janet",
        include_str!("../../../builtins/design.janet"),
    ),
    (
        "devtools",
        "builtins/devtools.janet",
        include_str!("../../../builtins/devtools.janet"),
    ),
    (
        "ecosystem",
        "builtins/ecosystem.janet",
        include_str!("../../../builtins/ecosystem.janet"),
    ),
    (
        "which_key",
        "builtins/which_key.janet",
        include_str!("../../../builtins/which_key.janet"),
    ),
    (
        "janet_eval",
        "builtins/janet_eval.janet",
        include_str!("../../../builtins/janet_eval.janet"),
    ),
    (
        "net",
        "builtins/net.janet",
        include_str!("../../../builtins/net.janet"),
    ),
    (
        "ssh_fs",
        "builtins/ssh_fs.janet",
        include_str!("../../../builtins/ssh_fs.janet"),
    ),
    (
        "scheduler",
        "builtins/scheduler.janet",
        include_str!("../../../builtins/scheduler.janet"),
    ),
    (
        "agent",
        "builtins/agent.janet",
        include_str!("../../../builtins/agent.janet"),
    ),
    (
        "frameworks",
        "builtins/frameworks.janet",
        include_str!("../../../builtins/frameworks.janet"),
    ),
    (
        "formatter",
        "builtins/formatter.janet",
        include_str!("../../../builtins/formatter.janet"),
    ),
    (
        "plugin_images",
        "builtins/plugin_images.janet",
        include_str!("../../../builtins/plugin_images.janet"),
    ),
];

/// Reset tracking when the Janet VM is re-initialized in tests.
pub fn reset_loaded() {
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Ensure a single deferred builtin module is loaded.  Returns `true` if the
/// module exists (whether freshly loaded or already loaded).
pub fn ensure_loaded(name: &str) -> bool {
    let Some(&(id, path, source)) = DEFERRED_BUILTINS
        .iter()
        .find(|&&(id, path, _)| id == name || path == name)
    else {
        return false;
    };
    {
        let mut set = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if !set.insert(id) {
            return true;
        }
    }
    load_builtin(path, source);
    true
}

/// Load all deferred builtins that have not been loaded yet.
pub fn load_all_deferred() {
    for &(id, _, _) in DEFERRED_BUILTINS {
        ensure_loaded(id);
    }
}

pub fn is_loaded(name: &str) -> bool {
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).contains(name)
}

unsafe extern "C-unwind" fn c_builtin_ensure(argc: i32, argv: *mut Janet) -> Janet {
    let Some(name) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("builtin/ensure requires a module name");
    };
    conv::boolean(ensure_loaded(&name))
}

pub fn register() -> Vec<JanetReg> {
    vec![JanetReg {
        name: c"builtin/ensure".as_ptr() as *const _,
        cfun: Some(c_builtin_ensure as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
        documentation: c"Load a deferred builtin module by name on demand".as_ptr() as *const _,
    }]
}
