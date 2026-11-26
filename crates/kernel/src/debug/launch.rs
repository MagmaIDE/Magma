//! Pre-launch target resolution for DAP sessions.
//!
//! Run configurations for compiled toolchains often invoke a build driver
//! (e.g. `cargo run`) rather than the final executable.  Handing the driver
//! directly to LLDB/CodeLLDB debugs the driver (or its rustup proxy, stopping
//! at `_dyld_start`) instead of the user's binary.  This module resolves such
//! configs to the compiled executable before starting the adapter.

use std::path::Path;
use std::process::Command;

use serde_json::Value;

use super::{Event, SessionId};
use crate::runtime::{BackgroundEvent, BackgroundHandle};

pub(super) fn resolve_launch_config(
    config: Value,
    session_id: SessionId,
    bg: &BackgroundHandle,
) -> Result<Value, String> {
    let Some(program) = config.get("program").and_then(Value::as_str) else {
        return Ok(config);
    };
    let is_cargo = Path::new(program)
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "cargo" || n == "cargo.exe");
    if !is_cargo {
        return Ok(config);
    }

    let raw_args: Vec<String> = config
        .get("args")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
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
    }
    Ok(resolved)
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
