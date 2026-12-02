//! Multi-backend DAP adapter command & pre-launch target resolution.
//!
//! Different DAP backends have different stdio flags (`gdb -i dap`, `dlv dap`)
//! and different expectations for launch arguments (compiled drivers like
//! `cargo run` or `go run`, Python `-m module`, and adapter-specific pretty
//! printers).  All backend differences stay isolated here so the rest of the
//! debug subsystem speaks pure DAP.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

use super::{Event, SessionId};
use crate::runtime::{BackgroundEvent, BackgroundHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AdapterKind {
    LldbDap,
    CodeLldb,
    Gdb,
    Delve,
    DebugPy,
    Other,
}

pub(super) fn classify_adapter(adapter: &str) -> AdapterKind {
    let bin = Path::new(adapter)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(adapter)
        .to_ascii_lowercase();
    let bin = bin.strip_suffix(".exe").unwrap_or(&bin);
    match bin {
        "lldb-dap" | "lldb-vscode" => AdapterKind::LldbDap,
        "codelldb" => AdapterKind::CodeLldb,
        "gdb" | "rust-gdb" => AdapterKind::Gdb,
        "dlv" | "dlv-dap" => AdapterKind::Delve,
        "debugpy" | "debugpy-adapter" => AdapterKind::DebugPy,
        _ => AdapterKind::Other,
    }
}

/// Build the `Command` that starts `adapter` speaking DAP over stdio.
pub(super) fn adapter_command(adapter: &str) -> Command {
    let mut parts = adapter.split_whitespace();
    let program = parts.next().unwrap_or(adapter);
    let explicit_args: Vec<&str> = parts.collect();
    let resolved = crate::util::exec::resolve_command(program);
    let mut cmd = Command::new(resolved);
    if !explicit_args.is_empty() {
        cmd.args(explicit_args);
        return cmd;
    }
    let bin = Path::new(program)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase();
    let bin = bin.strip_suffix(".exe").unwrap_or(&bin);
    match bin {
        "gdb" | "rust-gdb" => {
            cmd.args(["-i", "dap"]);
        }
        "dlv" => {
            cmd.arg("dap");
        }
        _ => {}
    }
    cmd
}

pub(super) fn resolve_launch_config(
    adapter: &str,
    config: Value,
    session_id: SessionId,
    bg: &BackgroundHandle,
) -> Result<Value, String> {
    let kind = classify_adapter(adapter);
    let Some(program) = config
        .get("program")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return Ok(config);
    };
    let bin = Path::new(&program)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&program)
        .to_string();
    let raw_args = extract_args(&config);

    if matches!(bin.as_str(), "cargo" | "cargo.exe") {
        return resolve_cargo_launch(kind, &program, &raw_args, config, session_id, bg);
    }
    if kind == AdapterKind::Delve && matches!(bin.as_str(), "go" | "go.exe") {
        return Ok(resolve_go_launch(&raw_args, config));
    }
    if kind == AdapterKind::DebugPy && matches!(bin.as_str(), "python" | "python3" | "python.exe") {
        return Ok(resolve_python_launch(&raw_args, config));
    }
    if matches!(
        kind,
        AdapterKind::CodeLldb | AdapterKind::LldbDap | AdapterKind::Gdb
    ) {
        if matches!(bin.as_str(), "cmake" | "cmake.exe") {
            return super::launch_c::resolve_cmake_launch(
                &program, &raw_args, config, session_id, bg,
            );
        }
        if matches!(bin.as_str(), "make" | "make.exe") {
            return super::launch_c::resolve_make_launch(
                &program, &raw_args, config, session_id, bg,
            );
        }
    }
    Ok(config)
}

fn resolve_cargo_launch(
    kind: AdapterKind,
    program: &str,
    raw_args: &[String],
    config: Value,
    session_id: SessionId,
    bg: &BackgroundHandle,
) -> Result<Value, String> {
    let Some(subcmd) = raw_args.first().map(String::as_str) else {
        return Ok(config);
    };
    if subcmd != "run" && subcmd != "test" {
        return Ok(config);
    }

    let (cargo_flags, prog_args) = split_cargo_args(&raw_args[1..]);
    let preferred_bin = find_bin_flag(&cargo_flags);
    let cwd = config.get("cwd").and_then(Value::as_str).unwrap_or("");

    bg.send_event(BackgroundEvent::Dap(Event::Output {
        session_id,
        category: "console".into(),
        output: format!("Building debug target ({program} {subcmd})…\n"),
    }));

    let mut cmd = Command::new(program);
    if subcmd == "run" {
        cmd.arg("build").arg("--message-format=json");
    } else {
        cmd.arg("test").arg("--no-run").arg("--message-format=json");
    }
    cmd.args(&cargo_flags);
    if !cwd.is_empty() {
        cmd.current_dir(cwd);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("failed to run {program}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first_err = stderr
            .lines()
            .find(|l| l.contains("error"))
            .or_else(|| stderr.lines().next())
            .unwrap_or("build failed");
        return Err(format!("cargo build failed: {first_err}"));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let executable = parse_cargo_executable(&stdout, preferred_bin)
        .ok_or_else(|| "cargo build produced no debuggable executable".to_string())?;

    bg.send_event(BackgroundEvent::Dap(Event::Output {
        session_id,
        category: "console".into(),
        output: format!("Launching {executable}\n"),
    }));

    let mut resolved = config;
    if let Some(obj) = resolved.as_object_mut() {
        obj.insert("program".into(), Value::String(executable));
        obj.insert(
            "args".into(),
            Value::Array(prog_args.into_iter().map(Value::String).collect()),
        );
        // Only plain lldb-dap needs Rust's LLDB pretty-printers injected;
        // CodeLLDB ships its own and GDB rejects LLDB commands.
        if kind == AdapterKind::LldbDap && !obj.contains_key("initCommands") {
            let init = rust_lldb_init_commands();
            if !init.is_empty() {
                obj.insert(
                    "initCommands".into(),
                    Value::Array(init.into_iter().map(Value::String).collect()),
                );
            }
        }
    }
    Ok(resolved)
}

fn resolve_go_launch(raw_args: &[String], mut config: Value) -> Value {
    match raw_args.first().map(String::as_str) {
        Some("run") => {
            let target = raw_args.get(1).cloned().unwrap_or_else(|| ".".to_string());
            let prog_args: Vec<Value> = raw_args
                .get(2..)
                .unwrap_or_default()
                .iter()
                .cloned()
                .map(Value::String)
                .collect();
            if let Some(obj) = config.as_object_mut() {
                obj.insert("mode".into(), Value::String("debug".into()));
                obj.insert("program".into(), Value::String(target));
                obj.insert("args".into(), Value::Array(prog_args));
            }
            config
        }
        Some("test") => {
            let mut target = ".".to_string();
            let mut test_args: Vec<Value> = Vec::new();
            let mut i = 1;
            while i < raw_args.len() {
                let arg = &raw_args[i];
                if arg == "-run"
                    && let Some(pat) = raw_args.get(i + 1)
                {
                    test_args.push(Value::String("-test.run".into()));
                    test_args.push(Value::String(pat.clone()));
                    i += 2;
                    continue;
                }
                if let Some(pat) = arg.strip_prefix("-run=") {
                    test_args.push(Value::String(format!("-test.run={pat}")));
                } else if arg == "-v" {
                    test_args.push(Value::String("-test.v".into()));
                } else if !arg.starts_with('-') {
                    target = arg.trim_end_matches("/...").to_string();
                    if target.is_empty() {
                        target = ".".to_string();
                    }
                }
                i += 1;
            }
            if let Some(obj) = config.as_object_mut() {
                obj.insert("mode".into(), Value::String("test".into()));
                obj.insert("program".into(), Value::String(target));
                obj.insert("args".into(), Value::Array(test_args));
            }
            config
        }
        _ => config,
    }
}

fn resolve_python_launch(raw_args: &[String], mut config: Value) -> Value {
    let Some(obj) = config.as_object_mut() else {
        return config;
    };
    if raw_args.first().map(String::as_str) == Some("-m")
        && let Some(module) = raw_args.get(1)
    {
        obj.remove("program");
        obj.insert("module".into(), Value::String(module.clone()));
        let rest: Vec<Value> = raw_args
            .get(2..)
            .unwrap_or_default()
            .iter()
            .cloned()
            .map(Value::String)
            .collect();
        obj.insert("args".into(), Value::Array(rest));
    } else if let Some(script) = raw_args.first() {
        obj.insert("program".into(), Value::String(script.clone()));
        let rest: Vec<Value> = raw_args
            .get(1..)
            .unwrap_or_default()
            .iter()
            .cloned()
            .map(Value::String)
            .collect();
        obj.insert("args".into(), Value::Array(rest));
    }
    config
}

fn extract_args(config: &Value) -> Vec<String> {
    config
        .get("args")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn rust_lldb_init_commands() -> Vec<String> {
    let Ok(out) = Command::new("rustc").args(["--print", "sysroot"]).output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let sysroot = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sysroot.is_empty() {
        return Vec::new();
    }
    let etc = Path::new(&sysroot).join("lib/rustlib/etc");
    let lookup = etc.join("lldb_lookup.py");
    let commands = etc.join("lldb_commands");
    if !lookup.is_file() || !commands.is_file() {
        return Vec::new();
    }
    vec![
        format!("command script import \"{}\"", lookup.display()),
        format!("command source -s 0 \"{}\"", commands.display()),
    ]
}

fn split_cargo_args(args: &[String]) -> (Vec<String>, Vec<String>) {
    match args.iter().position(|a| a == "--") {
        Some(pos) => (args[..pos].to_vec(), args[pos + 1..].to_vec()),
        None => (args.to_vec(), Vec::new()),
    }
}

fn find_bin_flag(flags: &[String]) -> Option<&str> {
    let mut iter = flags.iter();
    while let Some(arg) = iter.next() {
        if arg == "--bin" {
            return iter.next().map(String::as_str);
        }
        if let Some(name) = arg.strip_prefix("--bin=") {
            return Some(name);
        }
    }
    None
}

fn parse_cargo_executable(stdout: &str, preferred_bin: Option<&str>) -> Option<String> {
    let mut executables: Vec<(Option<String>, String)> = Vec::new();
    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("reason").and_then(Value::as_str) != Some("compiler-artifact") {
            continue;
        }
        let Some(exe) = v.get("executable").and_then(Value::as_str) else {
            continue;
        };
        let target_name = v
            .pointer("/target/name")
            .and_then(Value::as_str)
            .map(str::to_string);
        executables.push((target_name, exe.to_string()));
    }
    if let Some(wanted) = preferred_bin
        && let Some((_, exe)) = executables
            .iter()
            .rev()
            .find(|(name, _)| name.as_deref() == Some(wanted))
    {
        return Some(exe.clone());
    }
    executables.pop().map(|(_, exe)| exe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn classify_adapter_distinguishes_backends() {
        assert_eq!(classify_adapter("/usr/bin/lldb-dap"), AdapterKind::LldbDap);
        assert_eq!(classify_adapter("codelldb"), AdapterKind::CodeLldb);
        assert_eq!(classify_adapter("gdb"), AdapterKind::Gdb);
        assert_eq!(classify_adapter("dlv"), AdapterKind::Delve);
        assert_eq!(classify_adapter("debugpy"), AdapterKind::DebugPy);
        assert_eq!(classify_adapter("js-debug-adapter"), AdapterKind::Other);
    }

    #[test]
    fn adapter_command_supplies_stdio_flags_for_gdb_and_dlv() {
        let gdb_args: Vec<_> = adapter_command("gdb")
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(gdb_args, vec!["-i", "dap"]);

        let dlv_args: Vec<_> = adapter_command("dlv")
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(dlv_args, vec!["dap"]);

        let lldb = adapter_command("lldb-dap");
        assert_eq!(lldb.get_args().count(), 0);
    }

    #[test]
    fn go_and_python_launch_configs_translate_driver_invocations() {
        let go_cfg = resolve_go_launch(
            &["run".into(), "./cmd/srv".into(), "--port".into()],
            json!({"request": "launch", "program": "go", "args": ["run", "./cmd/srv", "--port"]}),
        );
        assert_eq!(go_cfg["mode"], "debug");
        assert_eq!(go_cfg["program"], "./cmd/srv");
        assert_eq!(go_cfg["args"], json!(["--port"]));

        let go_test_cfg = resolve_go_launch(
            &[
                "test".into(),
                "-v".into(),
                "-run".into(),
                "^TestAdd$".into(),
                "./pkg/...".into(),
            ],
            json!({"request": "launch", "program": "go"}),
        );
        assert_eq!(go_test_cfg["mode"], "test");
        assert_eq!(go_test_cfg["program"], "./pkg");
        assert_eq!(
            go_test_cfg["args"],
            json!(["-test.v", "-test.run", "^TestAdd$"])
        );

        let py_cfg = resolve_python_launch(
            &["-m".into(), "app".into(), "--debug".into()],
            json!({"request": "launch", "program": "python", "args": ["-m", "app", "--debug"]}),
        );
        assert!(py_cfg.get("program").is_none());
        assert_eq!(py_cfg["module"], "app");
        assert_eq!(py_cfg["args"], json!(["--debug"]));
    }

    #[test]
    fn split_cargo_args_separates_driver_flags_and_program_args() {
        let args: Vec<String> = ["--bin", "app", "--", "--port", "8080"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (cargo_flags, prog_args) = split_cargo_args(&args);
        assert_eq!(cargo_flags, vec!["--bin", "app"]);
        assert_eq!(prog_args, vec!["--port", "8080"]);
        assert_eq!(find_bin_flag(&cargo_flags), Some("app"));
    }

    #[test]
    fn parse_cargo_executable_picks_matching_bin_or_last_artifact() {
        let stdout = concat!(
            r#"{"reason":"compiler-artifact","target":{"name":"mylib"},"executable":null}"#,
            "\n",
            r#"{"reason":"compiler-artifact","target":{"name":"alpha"},"executable":"/p/target/debug/alpha"}"#,
            "\n",
            r#"{"reason":"compiler-artifact","target":{"name":"beta"},"executable":"/p/target/debug/beta"}"#,
            "\n"
        );
        assert_eq!(
            parse_cargo_executable(stdout, Some("alpha")).as_deref(),
            Some("/p/target/debug/alpha")
        );
        assert_eq!(
            parse_cargo_executable(stdout, None).as_deref(),
            Some("/p/target/debug/beta")
        );
        assert_eq!(parse_cargo_executable("", None), None);
    }
}
