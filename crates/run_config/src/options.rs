//! Typed run-configuration option schemas declared by language toolchains.
//!
//! Rust owns only the generic option kinds, how values map onto argv/env, and
//! command preview formatting.  Language plugins declare their own option
//! schemas in `manifest.janet`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunOptionKind {
    Bool,
    Enum,
    Str,
    Int,
}

impl RunOptionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Enum => "enum",
            Self::Str => "str",
            Self::Int => "int",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "bool" => Some(Self::Bool),
            "enum" => Some(Self::Enum),
            "str" | "string" => Some(Self::Str),
            "int" => Some(Self::Int),
            _ => None,
        }
    }
}

/// How a configured option value modifies the spawned command's args or env.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OptionApply {
    /// Append `flag` when a Bool option evaluates to `"true"`.
    Flag(String),
    /// Append `[flag, value]` when `value` is non-empty.
    FlagValue(String),
    /// Append `format!("{prefix}{value}")` when `value` is non-empty.
    PrefixValue(String),
    /// Append `value` as a single positional argument when non-empty.
    Positional,
    /// Split `value` on whitespace (respecting quotes) and append each token.
    SplitArgs,
    /// Set environment variable `name = value` when `value` is non-empty.
    Env(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunOptionSpec {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    pub kind: RunOptionKind,
    #[serde(default)]
    pub default: String,
    #[serde(default)]
    pub choices: Vec<String>,
    pub apply: OptionApply,
    /// Action names this option applies to; empty means all actions.
    #[serde(default)]
    pub actions: Vec<String>,
    /// When true, values equal to `default` are not emitted.
    #[serde(default)]
    pub omit_default: bool,
}

impl RunOptionSpec {
    /// True when this option applies to an action named `action_name` (or when
    /// `is_custom_config` is true, meaning the config is user-named rather than
    /// a known toolchain action).
    pub fn applies_to(&self, action_name: &str, is_custom_config: bool) -> bool {
        if self.actions.is_empty() || is_custom_config {
            return true;
        }
        let base = action_name
            .rsplit_once(':')
            .map(|(_, tail)| tail)
            .unwrap_or(action_name);
        self.actions.iter().any(|a| a == action_name || a == base)
    }
}

/// Split a shell-like argument string on whitespace, honoring single quotes,
/// double quotes, and backslash escapes outside single quotes.
pub fn split_shell_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut has_token = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                current.push(c);
            }
            continue;
        }
        if in_double {
            match c {
                '"' => in_double = false,
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                }
                _ => current.push(c),
            }
            continue;
        }
        match c {
            '\'' => {
                in_single = true;
                has_token = true;
            }
            '"' => {
                in_double = true;
                has_token = true;
            }
            '\\' => {
                has_token = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c if c.is_whitespace() => {
                if has_token {
                    out.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            _ => {
                has_token = true;
                current.push(c);
            }
        }
    }
    if has_token {
        out.push(current);
    }
    out
}

/// Apply ordered `specs` using `values` onto `base_args` and `base_env`.
pub fn apply_options(
    base_args: &[String],
    base_env: &HashMap<String, String>,
    values: &HashMap<String, String>,
    specs: &[&RunOptionSpec],
) -> (Vec<String>, HashMap<String, String>) {
    let mut args = base_args.to_vec();
    let mut env = base_env.clone();

    for spec in specs {
        let Some(raw) = values.get(&spec.key) else {
            continue;
        };
        let val = raw.trim();
        if spec.omit_default && val == spec.default.trim() {
            continue;
        }
        match &spec.apply {
            OptionApply::Flag(flag) => {
                if val.eq_ignore_ascii_case("true") {
                    args.push(flag.clone());
                }
            }
            OptionApply::FlagValue(flag) => {
                if !val.is_empty() {
                    args.push(flag.clone());
                    args.push(val.to_string());
                }
            }
            OptionApply::PrefixValue(prefix) => {
                if !val.is_empty() {
                    args.push(format!("{prefix}{val}"));
                }
            }
            OptionApply::Positional => {
                if !val.is_empty() {
                    args.push(val.to_string());
                }
            }
            OptionApply::SplitArgs => {
                args.extend(split_shell_args(val));
            }
            OptionApply::Env(var) => {
                if !val.is_empty() {
                    env.insert(var.clone(), val.to_string());
                }
            }
        }
    }

    (args, env)
}

/// Human-readable one-line preview of the resolved command, args, and env.
pub fn format_command_preview(
    command: &str,
    args: &[String],
    env: &HashMap<String, String>,
) -> String {
    let mut parts = Vec::new();
    let mut env_keys: Vec<&String> = env.keys().collect();
    env_keys.sort();
    for k in env_keys {
        if let Some(v) = env.get(k) {
            parts.push(format!("{k}={}", quote_if_needed(v)));
        }
    }
    if !command.trim().is_empty() {
        parts.push(quote_if_needed(command.trim()));
    }
    for a in args {
        parts.push(quote_if_needed(a));
    }
    parts.join(" ")
}

fn quote_if_needed(s: &str) -> String {
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c == '"') {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.to_string()
    }
}
