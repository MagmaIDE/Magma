//! Agent state model and core data types (editor-independent).

use std::collections::{HashMap, HashSet};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Default maximum model round-trips per session.
pub const MAX_TURNS: u8 = 40;

/// Cumulative token accounting for a session.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub context_window: u64,
}

impl TokenUsage {
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }

    pub fn fill_percent(&self) -> u8 {
        if self.context_window == 0 {
            return 0;
        }
        ((self.input_tokens.saturating_mul(100)) / self.context_window).min(100) as u8
    }
}

/// One live checklist item tracked by `todo_write`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub content: String,
    /// `"pending"` | `"in_progress"` | `"completed"`
    pub status: String,
}

/// Snapshot at the start of a user turn so the session can rewind or fork cleanly.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TurnCheckpoint {
    pub turn: usize,
    pub message_count: usize,
    pub transcript_len: usize,
    pub checkpoints: Vec<FileCheckpoint>,
}

/// Custom tool registered from Janet or an MCP server.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CustomToolSpec {
    pub name: String,
    pub description: String,
    pub parameters_json: String,
    /// Registered editor command name (or `"mcp:<server>:<tool>"`) invoked when called.
    pub command: String,
    pub requires_approval: bool,
}

/// Interaction mode governing tool access and system prompt behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentMode {
    /// Read-only Q&A: inspects files and diagnostics, never edits or runs commands.
    Ask,
    /// Explores the codebase and proposes a structured plan before executing.
    Plan,
    /// Full coding agent: reads, edits, and runs commands (with approval gates).
    #[default]
    Agent,
}

impl AgentMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentMode::Ask => "ask",
            AgentMode::Plan => "plan",
            AgentMode::Agent => "agent",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "ask" => AgentMode::Ask,
            "plan" => AgentMode::Plan,
            _ => AgentMode::Agent,
        }
    }
}

/// Snapshot of a file before the agent first modified it in a session.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileCheckpoint {
    pub path: String,
    /// Original file content before modification, or `None` if the file did not exist.
    pub before: Option<String>,
    /// Turn index when this checkpoint was recorded.
    pub turn: usize,
}

/// Status of an in-flight or completed agent session.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AgentStatus {
    Running,
    /// A tool call needs the user's approval before it executes; the session
    /// resumes (or declines) through the same loop.
    WaitingApproval,
    Completed,
    Failed,
}

impl AgentStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentStatus::Running => "running",
            AgentStatus::WaitingApproval => "waiting-approval",
            AgentStatus::Completed => "completed",
            AgentStatus::Failed => "failed",
        }
    }
}

/// One entry in a session's transcript — what the agent panel renders.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TranscriptEntry {
    /// Milliseconds since the session started; lets the UI show per-step
    /// elapsed time without wall-clock assumptions.
    pub at_ms: u64,
    pub kind: EntryKind,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EntryKind {
    /// A reasoning/plan step.
    Thought(String),
    /// Collapsible model chain-of-thought / extended thinking block.
    Thinking(String),
    /// A user message in a multi-turn conversation.
    User(String),
    /// A command the agent dispatched.
    Action {
        command: String,
        description: String,
    },
    /// The outcome of a foreground-executed step.
    StepOutput(String),
}

/// A tool call parked until the user approves or declines it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingApproval {
    pub call_id: String,
    pub tool: String,
    /// The call's raw arguments JSON, replayed verbatim on approval.
    pub arguments: String,
    /// What will run, as a single human-readable line.
    pub summary: String,
    /// Category for UI presentation: "command" | "edit" | "write" | "editor".
    pub kind: String,
    /// Target file path when editing or writing a file.
    pub file_path: String,
    /// Compact unified diff preview (or command details) for review before approval.
    pub diff_preview: String,
}

/// State for a single agent session.
#[derive(Debug, Clone)]
pub struct AgentSession {
    pub id: u64,
    pub prompt: String,
    pub status: AgentStatus,
    pub mode: AgentMode,
    pub result: Option<String>,
    pub error: Option<String>,
    pub transcript: Vec<TranscriptEntry>,
    /// Live streaming text buffer for the in-flight model turn.
    pub streaming_thought: String,
    /// Live streaming extended-thinking / reasoning buffer for the in-flight turn.
    pub streaming_thinking: String,
    /// LLM chat transcript (OpenAI message objects) for live sessions.
    pub messages: Vec<serde_json::Value>,
    /// Remaining model turns before the loop must stop.
    pub turns_left: u8,
    /// Maximum turns configured for this session.
    pub max_turns: u8,
    /// Cumulative token usage & active model context window.
    pub usage: TokenUsage,
    /// Live structured task list maintained by `todo_write`.
    pub todos: Vec<TodoItem>,
    /// Per-turn snapshots enabling rewind and fork.
    pub turn_checkpoints: Vec<TurnCheckpoint>,
    /// User follow-up steering prompts queued while the session is running.
    pub queued_prompts: Vec<String>,
    /// Optional git worktree path isolating this session's edits.
    pub worktree_path: Option<String>,
    /// When the session started; drives elapsed-time displays.
    pub created: Instant,
    /// Wall-clock unix timestamp when the session was created.
    pub created_epoch_secs: u64,
    /// Optional user-assigned session title.
    pub custom_title: Option<String>,
    /// The tool call awaiting approval, while status is `WaitingApproval`.
    pub pending: Option<PendingApproval>,
    /// Tool calls parked behind the pending one, to run after it resolves.
    pub queued_calls: Vec<crate::llm::ToolCall>,
    /// File paths the agent touched (read or edited), in order.
    pub files: Vec<String>,
    /// File paths the agent modified (written/edited) in this session.
    pub modified_files: Vec<String>,
    /// Pre-edit snapshots enabling per-file diff review and session revert.
    pub checkpoints: Vec<FileCheckpoint>,
    /// Tool keys approved for the remainder of this session.
    pub approved_tools: HashSet<String>,
    /// Provider + model serving this session, for the transcript header.
    pub provider: String,
    pub model: String,
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Tracks all active and completed agent sessions.
#[derive(Default)]
pub struct AgentManager {
    pub sessions: HashMap<u64, AgentSession>,
    pub policy: crate::policy::PermissionPolicy,
    pub custom_tools: Vec<CustomToolSpec>,
    next_id: u64,
}

impl AgentManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a new session in `Running` state and return its ID.
    pub fn create_session(&mut self, prompt: impl Into<String>) -> u64 {
        self.create_session_with(prompt, "", "")
    }

    /// Create a session tagged with the provider and model serving it.
    pub fn create_session_with(
        &mut self,
        prompt: impl Into<String>,
        provider: &str,
        model: &str,
    ) -> u64 {
        self.create_session_with_mode(prompt, provider, model, AgentMode::Agent)
    }

    /// Create a session tagged with provider, model, and interaction mode.
    pub fn create_session_with_mode(
        &mut self,
        prompt: impl Into<String>,
        provider: &str,
        model: &str,
        mode: AgentMode,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.sessions.insert(
            id,
            AgentSession {
                id,
                prompt: prompt.into(),
                status: AgentStatus::Running,
                mode,
                result: None,
                error: None,
                transcript: Vec::new(),
                streaming_thought: String::new(),
                streaming_thinking: String::new(),
                messages: Vec::new(),
                turns_left: MAX_TURNS,
                max_turns: MAX_TURNS,
                usage: TokenUsage::default(),
                todos: Vec::new(),
                turn_checkpoints: Vec::new(),
                queued_prompts: Vec::new(),
                worktree_path: None,
                created: Instant::now(),
                created_epoch_secs: now_epoch_secs(),
                custom_title: None,
                pending: None,
                queued_calls: Vec::new(),
                files: Vec::new(),
                modified_files: Vec::new(),
                checkpoints: Vec::new(),
                approved_tools: HashSet::new(),
                provider: provider.into(),
                model: model.into(),
            },
        );
        id
    }

    /// Restore persisted sessions and advance `next_id` past the highest restored id.
    pub fn restore_sessions(&mut self, sessions: Vec<AgentSession>) {
        for s in sessions {
            if s.id > self.next_id {
                self.next_id = s.id;
            }
            self.sessions.entry(s.id).or_insert(s);
        }
    }

    pub fn delete_session(&mut self, id: u64) -> bool {
        self.sessions.remove(&id).is_some()
    }

    pub fn rename_session(&mut self, id: u64, title: impl Into<String>) -> bool {
        if let Some(s) = self.sessions.get_mut(&id) {
            let trimmed = title.into().trim().to_string();
            s.custom_title = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
            true
        } else {
            false
        }
    }

    pub fn set_mode(&mut self, id: u64, mode: AgentMode) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.mode = mode;
        }
    }

    pub fn append_stream_delta(&mut self, id: u64, delta: &str) {
        if let Some(s) = self.sessions.get_mut(&id)
            && s.status == AgentStatus::Running
        {
            s.streaming_thought.push_str(delta);
        }
    }

    pub fn clear_stream(&mut self, id: u64) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.streaming_thought.clear();
            s.streaming_thinking.clear();
        }
    }

    pub fn append_thinking_delta(&mut self, id: u64, delta: &str) {
        if let Some(s) = self.sessions.get_mut(&id)
            && s.status == AgentStatus::Running
        {
            s.streaming_thinking.push_str(delta);
        }
    }

    pub fn note_thinking(&mut self, id: u64, thinking: &str) {
        if !thinking.trim().is_empty() {
            self.note_transcript(id, EntryKind::Thinking(thinking.to_string()));
        }
    }

    pub fn record_usage(&mut self, id: u64, input: u64, output: u64, context_window: Option<u64>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            if input > 0 {
                s.usage.input_tokens = input;
            }
            s.usage.output_tokens = s.usage.output_tokens.saturating_add(output);
            if let Some(win) = context_window
                && win > 0
            {
                s.usage.context_window = win;
            }
        }
    }

    pub fn set_todos(&mut self, id: u64, todos: Vec<TodoItem>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.todos = todos;
        }
    }

    pub fn queue_prompt(&mut self, id: u64, prompt: impl Into<String>) -> bool {
        if let Some(s) = self.sessions.get_mut(&id) {
            let p = prompt.into();
            if !p.trim().is_empty() {
                s.queued_prompts.push(p);
                return true;
            }
        }
        false
    }

    pub fn take_queued_prompts(&mut self, id: u64) -> Vec<String> {
        self.sessions
            .get_mut(&id)
            .map(|s| std::mem::take(&mut s.queued_prompts))
            .unwrap_or_default()
    }

    pub fn push_turn_checkpoint(&mut self, id: u64) {
        if let Some(s) = self.sessions.get_mut(&id) {
            let turn = s.turn_checkpoints.len();
            let cp = TurnCheckpoint {
                turn,
                message_count: s.messages.len(),
                transcript_len: s.transcript.len(),
                checkpoints: s.checkpoints.clone(),
            };
            s.turn_checkpoints.push(cp);
        }
    }

    pub fn set_worktree(&mut self, id: u64, path: Option<String>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.worktree_path = path;
        }
    }

    pub fn extend_turns(&mut self, id: u64, extra: u8) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.turns_left = s.turns_left.saturating_add(extra);
            s.max_turns = s.max_turns.max(s.turns_left);
        }
    }

    pub fn register_custom_tool(&mut self, spec: CustomToolSpec) {
        if let Some(existing) = self.custom_tools.iter_mut().find(|t| t.name == spec.name) {
            *existing = spec;
        } else {
            self.custom_tools.push(spec);
        }
    }

    pub fn unregister_custom_tool(&mut self, name: &str) -> bool {
        let before = self.custom_tools.len();
        self.custom_tools.retain(|t| t.name != name);
        self.custom_tools.len() < before
    }

    pub fn allow_for_session(&mut self, id: u64, key: impl Into<String>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.approved_tools.insert(key.into());
        }
    }

    pub fn is_allowed_for_session(&self, id: u64, key: &str) -> bool {
        self.sessions
            .get(&id)
            .is_some_and(|s| s.approved_tools.contains(key))
    }

    /// Record a pre-edit snapshot for `path` if one has not been captured yet.
    pub fn record_checkpoint(&mut self, id: u64, path: &str, before: Option<String>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            let canonical = path.trim().to_string();
            if canonical.is_empty() || s.checkpoints.iter().any(|c| c.path == canonical) {
                return;
            }
            let turn = s.transcript.len();
            s.checkpoints.push(FileCheckpoint {
                path: canonical,
                before,
                turn,
            });
        }
    }

    pub fn record_modified_file(&mut self, id: u64, path: &str) {
        if let Some(s) = self.sessions.get_mut(&id) {
            let canonical = path.trim().to_string();
            if !canonical.is_empty() && !s.modified_files.iter().any(|f| f == &canonical) {
                s.modified_files.push(canonical);
            }
        }
    }

    pub fn clear_checkpoints(&mut self, id: u64) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.checkpoints.clear();
            s.modified_files.clear();
        }
    }

    // ── LLM loop bookkeeping ───────────────────────────────────────────

    pub fn begin_messages(&mut self, id: u64, messages: Vec<serde_json::Value>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.messages = messages;
        }
    }

    pub fn append_messages(&mut self, id: u64, messages: Vec<serde_json::Value>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.messages.extend(messages);
        }
    }

    pub fn messages_of(&self, id: u64) -> Option<Vec<serde_json::Value>> {
        self.sessions.get(&id).map(|s| s.messages.clone())
    }

    pub fn turns_left_of(&self, id: u64) -> Option<u8> {
        self.sessions.get(&id).map(|s| s.turns_left)
    }

    pub fn spend_turn(&mut self, id: u64) -> Option<u8> {
        self.sessions.get_mut(&id).map(|s| {
            s.turns_left = s.turns_left.saturating_sub(1);
            s.turns_left
        })
    }

    pub fn request_stop(&mut self, id: u64) -> bool {
        self.sessions
            .get_mut(&id)
            .map(|s| {
                if s.status == AgentStatus::Running {
                    s.turns_left = 0;
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false)
    }

    pub fn note_transcript(&mut self, id: u64, kind: EntryKind) {
        if let Some(s) = self.sessions.get_mut(&id)
            && matches!(
                s.status,
                AgentStatus::Running | AgentStatus::WaitingApproval
            )
        {
            let at_ms = s.created.elapsed().as_millis() as u64;
            s.transcript.push(TranscriptEntry { at_ms, kind });
        }
    }

    pub fn note_thought(&mut self, id: u64, thought: &str) {
        self.note_transcript(id, EntryKind::Thought(thought.to_string()));
    }

    pub fn note_user(&mut self, id: u64, prompt: &str) {
        if let Some(s) = self.sessions.get_mut(&id) {
            let at_ms = s.created.elapsed().as_millis() as u64;
            s.transcript.push(TranscriptEntry {
                at_ms,
                kind: EntryKind::User(prompt.to_string()),
            });
        }
    }

    pub fn reopen_session(&mut self, id: u64, prompt: &str) -> bool {
        let Some(s) = self.sessions.get_mut(&id) else {
            return false;
        };
        s.status = AgentStatus::Running;
        s.result = None;
        s.error = None;
        s.turns_left = MAX_TURNS;
        s.pending = None;
        s.queued_calls.clear();
        let at_ms = s.created.elapsed().as_millis() as u64;
        s.transcript.push(TranscriptEntry {
            at_ms,
            kind: EntryKind::User(prompt.to_string()),
        });
        s.messages.push(serde_json::json!({
            "role": "user",
            "content": prompt,
        }));
        true
    }

    pub fn note_action(&mut self, id: u64, command: &str, description: &str) {
        self.note_transcript(
            id,
            EntryKind::Action {
                command: command.to_string(),
                description: description.to_string(),
            },
        );
    }

    pub fn note_step_output(&mut self, id: u64, output: &str) {
        self.note_transcript(id, EntryKind::StepOutput(output.to_string()));
    }

    // ── Approval gate ──────────────────────────────────────────────────

    /// Park `call` for user approval, keeping `queued` (the calls after it)
    /// for when the decision lands.  Returns false when the session is not
    /// in a state that can be parked.
    pub fn park_for_approval(
        &mut self,
        id: u64,
        call: crate::llm::ToolCall,
        summary: String,
        queued: Vec<crate::llm::ToolCall>,
    ) -> bool {
        self.park_for_approval_with_preview(
            id,
            call,
            summary,
            "command".into(),
            String::new(),
            String::new(),
            queued,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn park_for_approval_with_preview(
        &mut self,
        id: u64,
        call: crate::llm::ToolCall,
        summary: String,
        kind: String,
        file_path: String,
        diff_preview: String,
        queued: Vec<crate::llm::ToolCall>,
    ) -> bool {
        match self.sessions.get_mut(&id) {
            Some(s) if s.status == AgentStatus::Running && s.pending.is_none() => {
                s.pending = Some(PendingApproval {
                    call_id: call.id.clone(),
                    tool: call.name.clone(),
                    arguments: call.arguments.clone(),
                    summary,
                    kind,
                    file_path,
                    diff_preview,
                });
                s.queued_calls = queued;
                s.status = AgentStatus::WaitingApproval;
                true
            }
            _ => false,
        }
    }

    /// The call awaiting approval, if any.
    pub fn approval_of(&self, id: u64) -> Option<&PendingApproval> {
        self.sessions.get(&id).and_then(|s| s.pending.as_ref())
    }

    /// Most recent session with a decision pending, if any.
    pub fn any_pending(&self) -> Option<u64> {
        self.sessions
            .values()
            .filter(|s| s.pending.is_some())
            .map(|s| s.id)
            .max()
    }

    /// Resolve the pending call: back to `Running` with the queued calls
    /// handed to the caller.  Returns false when nothing was parked.
    pub fn take_approval(&mut self, id: u64) -> Option<Vec<crate::llm::ToolCall>> {
        let s = self.sessions.get_mut(&id)?;
        s.pending.take()?;
        s.status = AgentStatus::Running;
        Some(std::mem::take(&mut s.queued_calls))
    }

    // ── File tracking ──────────────────────────────────────────────────

    /// Record a file path the agent touched, deduplicated, order kept.
    pub fn record_file(&mut self, id: u64, path: &str) {
        if let Some(s) = self.sessions.get_mut(&id) {
            let canonical = path.trim().to_string();
            if !canonical.is_empty() && !s.files.iter().any(|f| f == &canonical) {
                s.files.push(canonical);
            }
        }
    }

    /// Elapsed milliseconds for a live or finished session.
    pub fn elapsed_ms(&self, id: u64) -> Option<u64> {
        self.sessions
            .get(&id)
            .map(|s| s.created.elapsed().as_millis() as u64)
    }

    pub fn complete_session(&mut self, id: u64, result: impl Into<String>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.status = AgentStatus::Completed;
            s.result = Some(result.into());
        }
    }

    pub fn fail_session(&mut self, id: u64, error: impl Into<String>) {
        if let Some(s) = self.sessions.get_mut(&id) {
            s.status = AgentStatus::Failed;
            s.error = Some(error.into());
        }
    }

    pub fn status(&self, id: u64) -> Option<&AgentStatus> {
        self.sessions.get(&id).map(|s| &s.status)
    }

    pub fn result(&self, id: u64) -> Option<&str> {
        self.sessions.get(&id).and_then(|s| s.result.as_deref())
    }

    pub fn list(&self) -> Vec<&AgentSession> {
        let mut v: Vec<_> = self.sessions.values().collect();
        v.sort_by_key(|s| s.id);
        v
    }

    pub fn count(&self) -> usize {
        self.sessions.len()
    }
}

/// A snapshot of editor state passed to the Planner on the background thread.
#[derive(Debug, Clone, Default)]
pub struct AgentContext {
    pub active_buffer_content: String,
    pub active_buffer_path: Option<String>,
    pub active_buffer_language: String,
    pub diagnostics: Vec<String>,
    pub symbols: Vec<String>,
    pub project_name: Option<String>,
    pub project_language: String,
    pub cursor_line: usize,
    pub cursor_col: usize,
}

impl AgentContext {
    pub fn to_prompt_string(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(ref p) = self.active_buffer_path {
            parts.push(format!("File: {p}"));
        }
        if !self.active_buffer_language.is_empty() {
            parts.push(format!("Language: {}", self.active_buffer_language));
        }
        if let Some(ref name) = self.project_name {
            parts.push(format!("Project: {name} ({})", self.project_language));
        }
        if !self.diagnostics.is_empty() {
            parts.push(format!("Diagnostics:\n{}", self.diagnostics.join("\n")));
        }
        if !self.symbols.is_empty() {
            parts.push(format!("Known symbols: {}", self.symbols.join(", ")));
        }
        if !self.active_buffer_content.is_empty() {
            let preview: String = self.active_buffer_content.chars().take(2048).collect();
            parts.push(format!("Buffer (first 2048 chars):\n{preview}"));
        }
        parts.join("\n\n")
    }
}

/// A single atomic action the agent wants the editor to perform.
#[derive(Debug, Clone)]
pub struct PlanStep {
    pub command: String,
    pub args: HashMap<String, String>,
    pub description: String,
}

/// An ordered sequence of steps produced by the Planner.
#[derive(Debug, Clone)]
pub struct Plan {
    pub steps: Vec<PlanStep>,
    pub rationale: String,
}

impl Plan {
    pub fn empty(rationale: impl Into<String>) -> Self {
        Plan {
            steps: Vec::new(),
            rationale: rationale.into(),
        }
    }
}

/// The result of executing a Plan.
#[derive(Debug, Clone)]
pub struct ExecutionResult {
    pub steps_executed: usize,
    pub steps_failed: usize,
    pub output: String,
}

/// Converts a goal string and editor context into a Plan.
pub trait Planner: Send + Sync {
    fn plan(&self, goal: &str, ctx: &AgentContext) -> Plan;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_complete_session() {
        let mut mgr = AgentManager::new();
        let id = mgr.create_session("do something");
        assert_eq!(mgr.status(id), Some(&AgentStatus::Running));
        mgr.complete_session(id, "done");
        assert_eq!(mgr.status(id), Some(&AgentStatus::Completed));
        assert_eq!(mgr.result(id), Some("done"));
    }

    #[test]
    fn create_and_fail_session() {
        let mut mgr = AgentManager::new();
        let id = mgr.create_session("will fail");
        mgr.fail_session(id, "oops");
        assert_eq!(mgr.status(id), Some(&AgentStatus::Failed));
        assert_eq!(mgr.sessions[&id].error.as_deref(), Some("oops"));
    }

    #[test]
    fn unknown_session_returns_none() {
        let mgr = AgentManager::new();
        assert!(mgr.status(999).is_none());
        assert!(mgr.result(999).is_none());
    }

    #[test]
    fn list_sorted_by_id() {
        let mut mgr = AgentManager::new();
        let a = mgr.create_session("a");
        let b = mgr.create_session("b");
        let ids: Vec<u64> = mgr.list().iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![a, b]);
    }

    #[test]
    fn count_tracks_sessions() {
        let mut mgr = AgentManager::new();
        assert_eq!(mgr.count(), 0);
        mgr.create_session("x");
        mgr.create_session("y");
        assert_eq!(mgr.count(), 2);
    }

    #[test]
    fn agent_status_as_str() {
        assert_eq!(AgentStatus::Running.as_str(), "running");
        assert_eq!(AgentStatus::WaitingApproval.as_str(), "waiting-approval");
        assert_eq!(AgentStatus::Completed.as_str(), "completed");
        assert_eq!(AgentStatus::Failed.as_str(), "failed");
    }

    #[test]
    fn approval_park_and_take_round_trip() {
        let mut mgr = AgentManager::new();
        let sid = mgr.create_session("x");
        let call = crate::llm::ToolCall {
            id: "c1".into(),
            name: "run_editor_command".into(),
            arguments: r#"{"command":"shell-command"}"#.into(),
        };
        let queued = vec![call.clone()];
        assert!(mgr.park_for_approval(sid, call, "shell-command".into(), queued));
        assert_eq!(mgr.status(sid), Some(&AgentStatus::WaitingApproval));
        assert_eq!(mgr.approval_of(sid).unwrap().tool, "run_editor_command");
        assert_eq!(mgr.any_pending(), Some(sid));
        // Transcript still lands while waiting (the action entry precedes).
        mgr.note_thought(sid, "mid-flight");
        assert_eq!(mgr.sessions[&sid].transcript.len(), 1);
        let queued = mgr.take_approval(sid).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(mgr.status(sid), Some(&AgentStatus::Running));
        assert!(mgr.approval_of(sid).is_none());
        assert_eq!(mgr.any_pending(), None);
    }

    #[test]
    fn park_rejected_when_not_running() {
        let mut mgr = AgentManager::new();
        let sid = mgr.create_session("x");
        mgr.complete_session(sid, "done");
        let call = crate::llm::ToolCall {
            id: "c1".into(),
            name: "run_editor_command".into(),
            arguments: "{}".into(),
        };
        assert!(!mgr.park_for_approval(sid, call, "x".into(), Vec::new()));
    }

    #[test]
    fn transcript_entries_carry_session_elapsed_time() {
        let mut mgr = AgentManager::new();
        let sid = mgr.create_session("x");
        mgr.note_thought(sid, "thinking");
        mgr.note_action(sid, "open-file", "open it");
        let entries = &mgr.sessions[&sid].transcript;
        assert_eq!(entries.len(), 2);
        assert!(entries[0].at_ms <= entries[1].at_ms);
    }

    #[test]
    fn record_file_deduplicates_in_order() {
        let mut mgr = AgentManager::new();
        let sid = mgr.create_session("x");
        mgr.record_file(sid, "src/a.rs");
        mgr.record_file(sid, "src/b.rs");
        mgr.record_file(sid, "src/a.rs");
        mgr.record_file(sid, "  ");
        assert_eq!(mgr.sessions[&sid].files, vec!["src/a.rs", "src/b.rs"]);
    }

    #[test]
    fn session_budget() {
        let mut mgr = AgentManager::new();
        let sid = mgr.create_session("x");
        assert_eq!(mgr.turns_left_of(sid), Some(MAX_TURNS));
        assert_eq!(mgr.spend_turn(sid), Some(MAX_TURNS - 1));
        assert!(mgr.request_stop(sid));
        assert_eq!(mgr.turns_left_of(sid), Some(0));
        mgr.complete_session(sid, "done");
        mgr.note_thought(sid, "late");
        assert!(mgr.sessions[&sid].transcript.is_empty());
    }
}
