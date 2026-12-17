//! Interactive rebase planner and non-interactive `git rebase -i` runner.

use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebaseAction {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

impl RebaseAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pick => "pick",
            Self::Reword => "reword",
            Self::Edit => "edit",
            Self::Squash => "squash",
            Self::Fixup => "fixup",
            Self::Drop => "drop",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "p" | "pick" => Some(Self::Pick),
            "r" | "reword" => Some(Self::Reword),
            "e" | "edit" => Some(Self::Edit),
            "s" | "squash" => Some(Self::Squash),
            "f" | "fixup" => Some(Self::Fixup),
            "d" | "drop" => Some(Self::Drop),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebaseEntry {
    pub action: RebaseAction,
    pub sha: String,
    pub subject: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RebasePlan {
    pub entries: Vec<RebaseEntry>,
}

impl RebasePlan {
    pub fn parse_todo(text: &str) -> Self {
        let mut entries = Vec::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.splitn(3, char::is_whitespace);
            let Some(act_str) = parts.next() else { continue };
            let Some(sha) = parts.next() else { continue };
            let subject = parts.next().unwrap_or("").trim().to_string();
            if let Some(action) = RebaseAction::parse(act_str) {
                entries.push(RebaseEntry {
                    action,
                    sha: sha.to_string(),
                    subject,
                });
            }
        }
        Self { entries }
    }

    pub fn set_action(&mut self, index: usize, action: RebaseAction) -> Result<(), String> {
        let entry = self
            .entries
            .get_mut(index)
            .ok_or_else(|| format!("rebase entry {index} out of range"))?;
        entry.action = action;
        Ok(())
    }

    pub fn move_entry(&mut self, from: usize, to: usize) -> Result<(), String> {
        if from >= self.entries.len() || to >= self.entries.len() {
            return Err("rebase move index out of range".to_string());
        }
        let item = self.entries.remove(from);
        self.entries.insert(to, item);
        Ok(())
    }

    pub fn to_todo_text(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(e.action.as_str());
            out.push(' ');
            out.push_str(&e.sha);
            if !e.subject.is_empty() {
                out.push(' ');
                out.push_str(&e.subject);
            }
            out.push('\n');
        }
        out
    }

    /// Build a rebase plan from `git log --reverse --oneline <onto>..HEAD`.
    pub fn load_commits(repo_root: &Path, onto: &str) -> Result<Self, String> {
        let range = format!("{onto}..HEAD");
        let output = Command::new("git")
            .args(["log", "--reverse", "--format=%h %s", &range])
            .current_dir(repo_root)
            .output()
            .map_err(|e| format!("failed to run git log: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        let mut entries = Vec::new();
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Some((sha, subject)) = line.split_once(' ') {
                entries.push(RebaseEntry {
                    action: RebaseAction::Pick,
                    sha: sha.to_string(),
                    subject: subject.to_string(),
                });
            }
        }
        Ok(Self { entries })
    }

    /// Execute this plan via `git rebase -i <onto>` using a generated sequence
    /// editor script that writes the planned todo file.
    pub fn execute(&self, repo_root: &Path, onto: &str) -> Result<String, String> {
        let tmp_dir = std::env::temp_dir();
        let pid = std::process::id();
        let todo_path = tmp_dir.join(format!("magma-rebase-todo-{pid}.txt"));
        std::fs::write(&todo_path, self.to_todo_text())
            .map_err(|e| format!("failed to write rebase todo: {e}"))?;
        let editor_cmd = format!(
            "cp '{}' \"$1\"",
            todo_path.to_string_lossy().replace('\'', "'\\''")
        );
        let output = Command::new("git")
            .args(["rebase", "-i", onto])
            .env("GIT_SEQUENCE_EDITOR", &editor_cmd)
            .current_dir(repo_root)
            .output()
            .map_err(|e| format!("failed to run git rebase: {e}"))?;
        let _ = std::fs::remove_file(&todo_path);
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reorders_and_formats_rebase_todo() {
        let todo = "# comment\npick a1b2c3d first commit\nsquash d4e5f60 second commit\ndrop 9999999 wip\n";
        let mut plan = RebasePlan::parse_todo(todo);
        assert_eq!(plan.entries.len(), 3);
        assert_eq!(plan.entries[1].action, RebaseAction::Squash);

        plan.move_entry(2, 0).unwrap();
        plan.set_action(0, RebaseAction::Fixup).unwrap();
        let rendered = plan.to_todo_text();
        assert_eq!(
            rendered,
            "fixup 9999999 wip\npick a1b2c3d first commit\nsquash d4e5f60 second commit\n"
        );
    }
}
