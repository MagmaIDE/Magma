//! C/C++ build-driver (CMake and Make) pre-launch executable resolution.
//!
//! Split from `launch.rs` to keep each file focused and within the size limit.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use serde_json::Value;

use super::{Event, SessionId};
use crate::runtime::{BackgroundEvent, BackgroundHandle};

pub(super) fn resolve_cmake_launch(
    program: &str,
    raw_args: &[String],
    config: Value,
    session_id: SessionId,
    bg: &BackgroundHandle,
) -> Result<Value, String> {
    let build_dir = extract_cmake_build_dir(raw_args).unwrap_or_else(|| "build".to_string());
    let cwd = config.get("cwd").and_then(Value::as_str).unwrap_or("");

    bg.send_event(BackgroundEvent::Dap(Event::Output {
        session_id,
        category: "console".into(),
        output: format!("Building CMake target ({program} --build {build_dir})…\n"),
    }));

    let mut cmd = Command::new(program);
    cmd.args(["--build", &build_dir]);
    if !cwd.is_empty() {
        cmd.current_dir(cwd);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("failed to run {program}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first_err = stderr.lines().next().unwrap_or("cmake build failed");
        return Err(format!("cmake build failed: {first_err}"));
    }

    let search_root = if cwd.is_empty() {
        PathBuf::from(&build_dir)
    } else {
        Path::new(cwd).join(&build_dir)
    };
    let executable = find_built_executable(&search_root).ok_or_else(|| {
        format!(
            "no debuggable executable found in {}",
            search_root.display()
        )
    })?;
    apply_resolved_executable(config, executable, session_id, bg)
}

pub(super) fn resolve_make_launch(
    program: &str,
    raw_args: &[String],
    config: Value,
    session_id: SessionId,
    bg: &BackgroundHandle,
) -> Result<Value, String> {
    let cwd = config.get("cwd").and_then(Value::as_str).unwrap_or("");
    let build_args: Vec<&str> = raw_args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "run")
        .collect();

    bg.send_event(BackgroundEvent::Dap(Event::Output {
        session_id,
        category: "console".into(),
        output: format!("Building Make target ({program})…\n"),
    }));

    let mut cmd = Command::new(program);
    cmd.args(&build_args);
    if !cwd.is_empty() {
        cmd.current_dir(cwd);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("failed to run {program}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first_err = stderr.lines().next().unwrap_or("make failed");
        return Err(format!("make failed: {first_err}"));
    }

    let root = if cwd.is_empty() {
        PathBuf::from(".")
    } else {
        PathBuf::from(cwd)
    };
    let executable = find_built_executable(&root)
        .ok_or_else(|| format!("no debuggable executable found in {}", root.display()))?;
    apply_resolved_executable(config, executable, session_id, bg)
}

fn apply_resolved_executable(
    mut config: Value,
    executable: PathBuf,
    session_id: SessionId,
    bg: &BackgroundHandle,
) -> Result<Value, String> {
    let exe = executable.to_string_lossy().into_owned();
    bg.send_event(BackgroundEvent::Dap(Event::Output {
        session_id,
        category: "console".into(),
        output: format!("Launching {exe}\n"),
    }));
    if let Some(obj) = config.as_object_mut() {
        obj.insert("program".into(), Value::String(exe));
        obj.insert("args".into(), Value::Array(Vec::new()));
    }
    Ok(config)
}

pub(super) fn extract_cmake_build_dir(args: &[String]) -> Option<String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--build" {
            return iter.next().cloned();
        }
        if let Some(dir) = arg.strip_prefix("--build=") {
            return Some(dir.to_string());
        }
    }
    None
}

/// Find the most recently modified native executable under `dir`, checking
/// `dir`, `dir/build`, `dir/bin`, and `dir/Debug` while skipping CMake
/// internals, scripts, libraries, and object files.
pub(super) fn find_built_executable(dir: &Path) -> Option<PathBuf> {
    let candidates = [
        dir.to_path_buf(),
        dir.join("build"),
        dir.join("bin"),
        dir.join("Debug"),
    ];
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for sub in candidates {
        let Ok(entries) = std::fs::read_dir(&sub) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !is_candidate_executable(&path) {
                continue;
            }
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime >= *t) {
                best = Some((mtime, path));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn is_candidate_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let ext = ext.to_ascii_lowercase();
        if matches!(
            ext.as_str(),
            "o" | "obj"
                | "a"
                | "lib"
                | "so"
                | "dylib"
                | "dll"
                | "cmake"
                | "txt"
                | "json"
                | "sh"
                | "py"
                | "c"
                | "h"
                | "cpp"
                | "hpp"
                | "md"
        ) {
            return false;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_cmake_build_dir_reads_split_and_equals_forms() {
        assert_eq!(
            extract_cmake_build_dir(&[
                "--build".into(),
                "out".into(),
                "--target".into(),
                "run".into()
            ]),
            Some("out".into())
        );
        assert_eq!(
            extract_cmake_build_dir(&["--build=cmake-build-debug".into()]),
            Some("cmake-build-debug".into())
        );
        assert_eq!(extract_cmake_build_dir(&["-S".into(), ".".into()]), None);
    }

    #[cfg(unix)]
    #[test]
    fn find_built_executable_picks_native_binary_and_skips_libs() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("magma-launch-c-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();

        let lib = dir.join("bin/libfoo.so");
        std::fs::write(&lib, b"").unwrap();
        std::fs::set_permissions(&lib, std::fs::Permissions::from_mode(0o755)).unwrap();

        let exe = dir.join("bin/app");
        std::fs::write(&exe, b"").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(find_built_executable(&dir), Some(exe));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
