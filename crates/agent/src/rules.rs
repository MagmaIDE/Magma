//! Project/user rules auto-loading (`AGENTS.md`, `CLAUDE.md`, `.magma/rules/`)
//! and custom slash command expansion (`.magma/commands/*.md` + built-ins).

use std::path::{Path, PathBuf};

const MAX_RULES_CHARS: usize = 16_000;

/// A reusable slash command prompt template or built-in action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashCommand {
    pub name: String,
    pub description: String,
    pub template: String,
    pub builtin: bool,
}

/// Result of parsing a user message starting with `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashAction {
    /// Summarize older turns in the current session.
    Compact,
    /// Start a fresh conversation.
    Clear,
    /// Rewind the session to the given turn index (or latest if `None`).
    Rewind(Option<usize>),
    /// Fork the session at the given turn index (or latest if `None`).
    Fork(Option<usize>),
    /// Toggle or create a git worktree for the current session.
    Worktree(String),
    /// Expand into a full prompt sent to the model.
    Prompt(String),
}

/// Discover and concatenate project and user rules into a single prompt section.
pub fn load_project_rules(root: Option<&Path>) -> String {
    let mut sections: Vec<(String, String)> = Vec::new();

    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let user_rules = PathBuf::from(home).join(".config/magma/rules.md");
        if let Ok(body) = std::fs::read_to_string(&user_rules)
            && !body.trim().is_empty()
        {
            sections.push(("~/.config/magma/rules.md".to_string(), body));
        }
    }

    if let Some(root) = root {
        for rel in ["AGENTS.md", "CLAUDE.md", ".magma/rules.md"] {
            let p = root.join(rel);
            if let Ok(body) = std::fs::read_to_string(&p)
                && !body.trim().is_empty()
            {
                sections.push((rel.to_string(), body));
            }
        }
        let rules_dir = root.join(".magma/rules");
        if let Ok(entries) = std::fs::read_dir(&rules_dir) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("md"))
                .collect();
            paths.sort();
            for p in paths {
                if let Ok(body) = std::fs::read_to_string(&p)
                    && !body.trim().is_empty()
                {
                    let label = p
                        .file_name()
                        .map(|n| format!(".magma/rules/{}", n.to_string_lossy()))
                        .unwrap_or_else(|| ".magma/rules/rule.md".to_string());
                    sections.push((label, body));
                }
            }
        }
    }

    if sections.is_empty() {
        return String::new();
    }

    let mut out = String::from("Project & user instructions:\n");
    for (label, body) in sections {
        out.push_str(&format!("\n--- {label} ---\n{}\n", body.trim()));
    }
    if out.chars().count() > MAX_RULES_CHARS {
        let cut: String = out.chars().take(MAX_RULES_CHARS).collect();
        format!("{cut}\n…[rules truncated]")
    } else {
        out
    }
}

/// Return all available slash commands (built-ins + `.magma/commands/*.md`).
pub fn list_slash_commands(root: Option<&Path>) -> Vec<SlashCommand> {
    let mut cmds = vec![
        SlashCommand {
            name: "compact".into(),
            description: "Summarize older turns to free context window".into(),
            template: String::new(),
            builtin: true,
        },
        SlashCommand {
            name: "clear".into(),
            description: "Start a new conversation".into(),
            template: String::new(),
            builtin: true,
        },
        SlashCommand {
            name: "rewind".into(),
            description: "Rewind conversation and files to an earlier turn".into(),
            template: String::new(),
            builtin: true,
        },
        SlashCommand {
            name: "fork".into(),
            description: "Fork this conversation into a new session".into(),
            template: String::new(),
            builtin: true,
        },
        SlashCommand {
            name: "worktree".into(),
            description: "Isolate this session in a git worktree".into(),
            template: String::new(),
            builtin: true,
        },
        SlashCommand {
            name: "review".into(),
            description: "Review current git diff for bugs, edge cases, and style".into(),
            template: "Review the current git diff (`git diff`) for bugs, regressions, edge cases, and adherence to project rules. Report concise, actionable findings.".into(),
            builtin: true,
        },
        SlashCommand {
            name: "test".into(),
            description: "Run the project test suite and fix any failures".into(),
            template: "Run the project's test suite, analyze any failures, and propose or apply fixes.".into(),
            builtin: true,
        },
        SlashCommand {
            name: "fix-diags".into(),
            description: "Inspect workspace diagnostics and fix errors".into(),
            template: "Inspect workspace diagnostics using workspace_diagnostics and fix all compiler or linter errors.".into(),
            builtin: true,
        },
    ];

    if let Some(root) = root {
        let dir = root.join(".magma/commands");
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("md"))
                .collect();
            paths.sort();
            for p in paths {
                if let (Some(stem), Ok(body)) = (
                    p.file_stem().and_then(|s| s.to_str()),
                    std::fs::read_to_string(&p),
                ) {
                    let desc = body
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("Custom command")
                        .trim_start_matches('#')
                        .trim()
                        .to_string();
                    cmds.push(SlashCommand {
                        name: stem.to_string(),
                        description: desc,
                        template: body.trim().to_string(),
                        builtin: false,
                    });
                }
            }
        }
    }
    cmds
}

/// Parse a user prompt for a leading `/command [args]`.
pub fn parse_slash_command(input: &str, root: Option<&Path>) -> Option<SlashAction> {
    let trimmed = input.trim();
    let rest = trimmed.strip_prefix('/')?;
    let mut parts = rest.splitn(2, char::is_whitespace);
    let name = parts.next()?.trim().to_ascii_lowercase();
    let args = parts.next().unwrap_or("").trim();

    match name.as_str() {
        "compact" => Some(SlashAction::Compact),
        "clear" => Some(SlashAction::Clear),
        "rewind" => Some(SlashAction::Rewind(args.parse::<usize>().ok())),
        "fork" => Some(SlashAction::Fork(args.parse::<usize>().ok())),
        "worktree" => Some(SlashAction::Worktree(args.to_string())),
        _ => {
            let cmd = list_slash_commands(root)
                .into_iter()
                .find(|c| c.name.eq_ignore_ascii_case(&name))?;
            if cmd.template.is_empty() {
                return None;
            }
            let expanded = if args.is_empty() {
                cmd.template
            } else if cmd.template.contains("$ARGUMENTS") {
                cmd.template.replace("$ARGUMENTS", args)
            } else {
                format!("{}\n\nAdditional context: {args}", cmd.template)
            };
            Some(SlashAction::Prompt(expanded))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_agents_md_and_custom_commands() {
        let dir = std::env::temp_dir().join(format!("magma_rules_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".magma/commands")).unwrap();
        std::fs::write(dir.join("AGENTS.md"), "# Rules\nAlways write tests.").unwrap();
        std::fs::write(
            dir.join(".magma/commands/ship.md"),
            "Prepare release for $ARGUMENTS",
        )
        .unwrap();

        let rules = load_project_rules(Some(&dir));
        assert!(rules.contains("Always write tests."));

        let action = parse_slash_command("/ship v1.2", Some(&dir));
        assert_eq!(
            action,
            Some(SlashAction::Prompt("Prepare release for v1.2".into()))
        );
        assert_eq!(
            parse_slash_command("/compact", Some(&dir)),
            Some(SlashAction::Compact)
        );
        assert_eq!(
            parse_slash_command("/rewind 2", Some(&dir)),
            Some(SlashAction::Rewind(Some(2)))
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
