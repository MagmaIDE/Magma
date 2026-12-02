//! Granular permission policies for agent tool calls:
//! glob/prefix allow & deny rules, destructive command guardrails,
//! and optional auto-approval for strictly read-only shell commands.

use serde_json::{Value, json};

use crate::llm::ToolCall;

/// Decision returned by evaluating a tool call against the policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionDecision {
    Allow,
    Ask,
    Deny(String),
}

/// Configurable permission policy attached to `AgentManager`.
#[derive(Debug, Clone)]
pub struct PermissionPolicy {
    pub allow_rules: Vec<String>,
    pub deny_rules: Vec<String>,
    pub auto_approve_readonly_shell: bool,
}

impl Default for PermissionPolicy {
    fn default() -> Self {
        Self {
            allow_rules: Vec::new(),
            deny_rules: vec![
                "shell:rm -rf /*".into(),
                "shell:rm -rf ~*".into(),
                "shell:git push --force*".into(),
                "shell:git push -f *".into(),
                "shell:git reset --hard*".into(),
                "shell:mkfs*".into(),
                "shell:dd if=*".into(),
            ],
            auto_approve_readonly_shell: false,
        }
    }
}

impl PermissionPolicy {
    pub fn add_allow_rule(&mut self, pattern: impl Into<String>) {
        let p = pattern.into().trim().to_string();
        if !p.is_empty() && !self.allow_rules.contains(&p) {
            self.allow_rules.push(p);
        }
    }

    pub fn add_deny_rule(&mut self, pattern: impl Into<String>) {
        let p = pattern.into().trim().to_string();
        if !p.is_empty() && !self.deny_rules.contains(&p) {
            self.deny_rules.push(p);
        }
    }

    /// Evaluate a tool call. Deny rules always win over allow rules.
    pub fn evaluate(&self, call: &ToolCall) -> PermissionDecision {
        let target = policy_target(call);

        for rule in &self.deny_rules {
            if glob_match(rule, &target) || glob_match(rule, &call.name) {
                return PermissionDecision::Deny(format!(
                    "blocked by permission policy rule '{rule}'"
                ));
            }
        }

        for rule in &self.allow_rules {
            if glob_match(rule, &target) || glob_match(rule, &call.name) {
                return PermissionDecision::Allow;
            }
        }

        if self.auto_approve_readonly_shell
            && let Some(cmd) = shell_command_of(call)
            && is_readonly_shell_command(cmd)
        {
            return PermissionDecision::Allow;
        }

        PermissionDecision::Ask
    }
}

/// Normalize a tool call into a matchable string like `"shell:cargo test"` or `"edit_file:src/main.rs"`.
pub fn policy_target(call: &ToolCall) -> String {
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    match call.name.as_str() {
        "run_command" | "shell_command" | "bash" | "terminal" | "exec" => {
            let cmd = args
                .get("command")
                .or_else(|| args.get("cmd"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            format!("shell:{cmd}")
        }
        "edit_file" | "write_file" | "read_file" => {
            let path = args.get("path").and_then(Value::as_str).unwrap_or("");
            format!("{}:{path}", call.name)
        }
        "run_editor_command" => {
            let cmd = args.get("command").and_then(Value::as_str).unwrap_or("");
            format!("editor:{cmd}")
        }
        other => other.to_string(),
    }
}

fn shell_command_of(call: &ToolCall) -> Option<&str> {
    if !matches!(
        call.name.as_str(),
        "run_command" | "shell_command" | "bash" | "terminal" | "exec"
    ) {
        return None;
    }
    let idx = call.arguments.find("\"command\"")?;
    let rest = &call.arguments[idx..];
    let colon = rest.find(':')?;
    let val = rest[colon + 1..].trim_start();
    let stripped = val.strip_prefix('"')?;
    let end = stripped.find('"')?;
    Some(&stripped[..end])
}

/// Conservative check for strictly read-only shell commands with no shell chaining/redirection.
pub fn is_readonly_shell_command(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return false;
    }
    const FORBIDDEN: &[&str] = &["|", ">", "<", ";", "&&", "||", "`", "$(", "\n"];
    if FORBIDDEN.iter().any(|tok| trimmed.contains(tok)) {
        return false;
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    match parts.as_slice() {
        [
            "ls" | "pwd" | "whoami" | "which" | "wc" | "head" | "tail" | "cat" | "rg" | "grep",
            ..,
        ] => true,
        ["git", sub, ..] => matches!(
            *sub,
            "status" | "diff" | "log" | "show" | "branch" | "rev-parse" | "ls-files"
        ),
        ["cargo", sub, ..] => matches!(*sub, "check" | "clippy" | "metadata" | "tree"),
        _ => false,
    }
}

/// Simple wildcard matcher supporting `*` (zero or more chars).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut star_pi, mut star_ti) = (None, 0);

    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(cmd: &str) -> ToolCall {
        ToolCall {
            id: "1".into(),
            name: "run_command".into(),
            arguments: json!({ "command": cmd }).to_string(),
        }
    }

    #[test]
    fn deny_rules_override_allow_rules() {
        let mut pol = PermissionPolicy::default();
        pol.add_allow_rule("shell:git *");
        assert_eq!(pol.evaluate(&sh("git status")), PermissionDecision::Allow);
        assert!(matches!(
            pol.evaluate(&sh("git push --force origin main")),
            PermissionDecision::Deny(_)
        ));
    }

    #[test]
    fn readonly_shell_detection_rejects_chaining() {
        assert!(is_readonly_shell_command("git status"));
        assert!(is_readonly_shell_command("cargo check --all"));
        assert!(!is_readonly_shell_command("git status && rm -rf ."));
        assert!(!is_readonly_shell_command("cat a > b"));
        assert!(!is_readonly_shell_command("rm file.txt"));
    }
}
