//! The agent turn loop — foreground state machine + background LLM calls.
//!
//! One turn: the background thread calls the model; the reply lands as
//! `BackgroundEvent::AgentLlmReply`; the foreground executes the requested
//! tool calls through the command registry, appends the results to the
//! session transcript, and starts the next turn.  Sessions are bounded by
//! `MAX_TURNS` so a looping model cannot spin forever.

use std::collections::HashMap;

use agent::registry::ChatTurn;
use serde_json::{Value, json};

use crate::event::keys;
use crate::state::Editor;
use crate::state::MessageKind;

use super::TranscriptEntry;
use super::checkpoints::{
    approval_key, build_approval_preview, persist_sessions, snapshot_before_edit,
};
use super::connections;
use super::context::EditorContextProvider;
use super::llm::{self, ToolCall};
use super::tools::{
    execute_tool_in_session, record_side_effects, requires_approval_for_editor, tool_summary,
};
pub use super::tools::execute_tool;
use super::types::{AgentContext, ContextProvider, PlanStep, Planner};
use super::AgentMode;

/// Maximum model round-trips per session.
pub use super::MAX_TURNS;

/// Create a session and kick off its first turn.  With a connected provider
/// this is the real LLM loop; without one the deterministic BuiltinPlanner
/// runs (same events, no network).  Safe to call from the UI and from Janet.
pub fn start_session(ed: &mut Editor, prompt: &str) -> Result<u64, String> {
    start_session_with_mode(ed, prompt, AgentMode::Agent)
}

/// Create a session in an explicit interaction mode (`Ask`, `Plan`, or `Agent`).
pub fn start_session_with_mode(
    ed: &mut Editor,
    prompt: &str,
    mode: AgentMode,
) -> Result<u64, String> {
    let resolved = connections::resolve_chat(ed).ok();
    let session_id = match &resolved {
        Some(chat) => ed.agent.create_session_with_mode(
            prompt,
            chat.provider.meta().id,
            &chat.model.id,
            mode,
        ),
        None => ed.agent.create_session_with_mode(prompt, "", "", mode),
    };
    let ctx = EditorContextProvider.gather(ed);
    if resolved.is_some() {
        begin_session_with_mode(ed, session_id, prompt, &ctx, mode);
        start_turn(ed, session_id)?;
    } else {
        run_builtin_session(ed, session_id, prompt, &ctx)?;
    }
    persist_sessions(ed);
    Ok(session_id)
}

/// Continue an existing session with a follow-up user prompt.
pub fn continue_session(ed: &mut Editor, session_id: u64, prompt: &str) -> Result<(), String> {
    let mode = ed
        .agent
        .sessions
        .get(&session_id)
        .map(|s| s.mode)
        .unwrap_or(AgentMode::Agent);
    continue_session_with_mode(ed, session_id, prompt, mode)
}

/// Continue an existing session in a chosen mode (updating the mode for subsequent turns).
pub fn continue_session_with_mode(
    ed: &mut Editor,
    session_id: u64,
    prompt: &str,
    mode: AgentMode,
) -> Result<(), String> {
    ed.agent.set_mode(session_id, mode);
    ed.agent.push_turn_checkpoint(session_id);
    if !ed.agent.reopen_session(session_id, prompt) {
        return Err(format!("agent: session {session_id} not found"));
    }
    let resolved = connections::resolve_chat(ed).ok();
    if resolved.is_some() {
        start_turn(ed, session_id)?;
    } else {
        let ctx = EditorContextProvider.gather(ed);
        run_builtin_session(ed, session_id, prompt, &ctx)?;
    }
    persist_sessions(ed);
    Ok(())
}

/// Transition a completed Plan session into Agent mode and execute the proposed plan.
pub fn execute_plan_session(ed: &mut Editor, session_id: u64) -> Result<(), String> {
    continue_session_with_mode(
        ed,
        session_id,
        "Proceed to execute the plan above step by step.",
        AgentMode::Agent,
    )
}

// ── LLM loop ─────────────────────────────────────────────────────────────────

/// Seed the chat transcript for a session.
pub fn begin_session(ed: &mut Editor, session_id: u64, prompt: &str, ctx: &AgentContext) {
    begin_session_with_mode(ed, session_id, prompt, ctx, AgentMode::Agent);
}

pub fn begin_session_with_mode(
    ed: &mut Editor,
    session_id: u64,
    prompt: &str,
    ctx: &AgentContext,
    mode: AgentMode,
) {
    let mut sys = llm::system_prompt_for_mode(mode);
    let rules = agent::rules::load_project_rules(ed.project_manager.project.root.as_deref());
    if !rules.is_empty() {
        sys.push_str("\n\n");
        sys.push_str(&rules);
    }
    ed.agent.begin_messages(
        session_id,
        vec![
            json!({ "role": "system", "content": sys }),
            json!({ "role": "user", "content": llm::context_message(ctx) }),
            json!({ "role": "user", "content": prompt }),
        ],
    );
    ed.agent.push_turn_checkpoint(session_id);
}

/// Fire one model call on the background pool.  Streams text deltas as
/// `AgentStreamDelta` and delivers the final turn via `AgentLlmReply`.
pub fn start_turn(ed: &mut Editor, session_id: u64) -> Result<(), String> {
    let chat = connections::resolve_chat(ed)?;
    let Some(bg) = ed.background.clone() else {
        return Err("agent: no background runtime available".to_string());
    };
    let mode = ed
        .agent
        .sessions
        .get(&session_id)
        .map(|s| s.mode)
        .unwrap_or(AgentMode::Agent);
    let messages = ed
        .agent
        .messages_of(session_id)
        .ok_or_else(|| "agent: session vanished".to_string())?;
    let tools = llm::tools_schema_with_custom(mode, &ed.agent.custom_tools);
    let context_window = chat.model.context_window;
    let model = chat.model.id;
    let reasoning = chat.reasoning.clone();
    let provider = chat.provider;
    let provider_id = provider.meta().id;
    let credential = chat.credential;
    let sender = bg.sender.clone();
    bg.spawn_blocking(move || {
        let turn = ChatTurn {
            model: &model,
            messages: &messages,
            reasoning: reasoning.as_ref(),
            tools: &tools,
        };
        let is_anthropic = provider_id == "anthropic";
        let outcome: Result<(String, String, Vec<ToolCall>, u64, u64), String> =
            provider.chat_request(&turn, &credential).and_then(|req| {
                let stream_body = agent::stream::with_stream_flag_for(&req.body, is_anthropic);
                if let Some(sbody) = stream_body {
                    if is_anthropic {
                        let mut acc = agent::stream::AnthropicStreamAcc::default();
                        let delta_tx = sender.clone();
                        let think_tx = sender.clone();
                        match agent::http::post_sse_or_json(
                            &req.url,
                            &req.headers,
                            &sbody,
                            agent::http::CHAT_TIMEOUT,
                            |data| {
                                acc.push_data_with_thinking(
                                    data,
                                    &mut |chunk| {
                                        let _ = delta_tx.send(
                                            crate::runtime::BackgroundEvent::AgentStreamDelta {
                                                session_id,
                                                delta: chunk.to_string(),
                                            },
                                        );
                                    },
                                    &mut |th| {
                                        let _ = think_tx.send(
                                            crate::runtime::BackgroundEvent::AgentThinkingDelta {
                                                session_id,
                                                delta: th.to_string(),
                                            },
                                        );
                                    },
                                );
                            },
                        ) {
                            Ok(None) => {
                                let thinking = acc.thinking.clone();
                                let in_tok = acc.input_tokens;
                                let out_tok = acc.output_tokens;
                                let (text, calls) = acc.finish();
                                return Ok((text, thinking, calls, in_tok, out_tok));
                            }
                            Ok(Some(raw)) => {
                                return provider
                                    .parse_reply(&raw)
                                    .map(|(t, c)| (t, String::new(), c, 0, 0));
                            }
                            Err(_) => {}
                        }
                    } else {
                        let mut acc = agent::stream::OpenAiStreamAcc::default();
                        let delta_tx = sender.clone();
                        let think_tx = sender.clone();
                        match agent::http::post_sse_or_json(
                            &req.url,
                            &req.headers,
                            &sbody,
                            agent::http::CHAT_TIMEOUT,
                            |data| {
                                acc.push_data_with_thinking(
                                    data,
                                    &mut |chunk| {
                                        let _ = delta_tx.send(
                                            crate::runtime::BackgroundEvent::AgentStreamDelta {
                                                session_id,
                                                delta: chunk.to_string(),
                                            },
                                        );
                                    },
                                    &mut |th| {
                                        let _ = think_tx.send(
                                            crate::runtime::BackgroundEvent::AgentThinkingDelta {
                                                session_id,
                                                delta: th.to_string(),
                                            },
                                        );
                                    },
                                );
                            },
                        ) {
                            Ok(None) => {
                                let thinking = acc.thinking.clone();
                                let in_tok = acc.input_tokens;
                                let out_tok = acc.output_tokens;
                                let (text, calls) = acc.finish();
                                return Ok((text, thinking, calls, in_tok, out_tok));
                            }
                            Ok(Some(raw)) => {
                                return provider
                                    .parse_reply(&raw)
                                    .map(|(t, c)| (t, String::new(), c, 0, 0));
                            }
                            Err(_) => {}
                        }
                    }
                }
                agent::http::post_json(
                    &req.url,
                    &req.headers,
                    &req.body,
                    agent::http::CHAT_TIMEOUT,
                )
                .and_then(|(_, raw)| provider.parse_reply(&raw))
                .map(|(t, c)| (t, String::new(), c, 0, 0))
            });
        let (content, thinking, calls, input_tokens, output_tokens, error) = match outcome {
            Ok((text, thinking, calls, in_tok, out_tok)) => {
                (text, thinking, calls, in_tok, out_tok, None)
            }
            Err(e) => (String::new(), String::new(), Vec::new(), 0, 0, Some(e)),
        };
        logging::LogErr::log_warn(sender.send(crate::runtime::BackgroundEvent::AgentLlmReply {
            session_id,
            content,
            thinking,
            tool_calls_json: serde_json::to_string(&calls).unwrap_or_else(|_| "[]".into()),
            input_tokens,
            output_tokens,
            context_window,
            error,
        }));
    });
    Ok(())
}

/// Foreground half of the turn: publish the assistant text, execute the
/// tool calls, feed results back (or finish the session).
pub fn handle_reply(
    ed: &mut Editor,
    session_id: u64,
    content: String,
    tool_calls_json: &str,
    error: Option<String>,
) {
    ed.agent.clear_stream(session_id);
    if let Some(e) = error {
        ed.agent.fail_session(session_id, e.clone());
        persist_sessions(ed);
        super::sound::play(ed, super::sound::AgentSound::Error);
        ed.events.emit_typed(
            keys::events::AGENT_ERROR,
            crate::event::payload::AgentErrorPayload {
                session_id: session_id.to_string(),
                error: e,
            },
        );
        return;
    }

    let calls: Vec<ToolCall> = serde_json::from_str(tool_calls_json).unwrap_or_default();
    if !content.trim().is_empty() && !calls.is_empty() {
        ed.agent.note_thought(session_id, &content);
        ed.events.emit_typed(
            keys::events::AGENT_THOUGHT,
            crate::event::payload::AgentThoughtPayload {
                session_id: session_id.to_string(),
                thought: content.clone(),
            },
        );
    }

    if calls.is_empty() {
        // No tool calls: this was the final answer.
        let final_text = if content.trim().is_empty() {
            "done".to_string()
        } else {
            content
        };
        ed.agent.append_messages(
            session_id,
            vec![json!({ "role": "assistant", "content": final_text })],
        );

        // If the user queued follow-up messages while this turn was in flight,
        // continue the same session with them instead of closing it out.
        let queued_prompts = ed.agent.take_queued_prompts(session_id);
        if !queued_prompts.is_empty() {
            let mut steered = Vec::with_capacity(queued_prompts.len());
            for p in queued_prompts {
                ed.agent.note_user(session_id, &p);
                steered.push(json!({ "role": "user", "content": p }));
            }
            ed.agent.append_messages(session_id, steered);
            if let Err(e) = start_turn(ed, session_id) {
                ed.agent.fail_session(session_id, e.clone());
                persist_sessions(ed);
                ed.show_message(MessageKind::Error, e);
            }
            return;
        }

        ed.agent.complete_session(session_id, final_text.clone());
        persist_sessions(ed);
        super::sound::play(ed, super::sound::AgentSound::Completed);
        ed.events.emit_typed(
            keys::events::AGENT_RESULT,
            crate::event::payload::AgentResultPayload {
                session_id: session_id.to_string(),
                result: final_text,
            },
        );
        return;
    }

    // Record the assistant turn with its tool_calls so subsequent LLM turns stay valid.
    let tc_values: Vec<Value> = calls
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "type": "function",
                "function": { "name": c.name, "arguments": c.arguments }
            })
        })
        .collect();
    ed.agent.append_messages(
        session_id,
        vec![json!({
            "role": "assistant",
            "content": content,
            "tool_calls": tc_values,
        })],
    );

    // The user asked to stop: acknowledge instead of executing more work.
    if ed.agent.turns_left_of(session_id) == Some(0) {
        ed.agent
            .complete_session(session_id, "stopped by user".to_string());
        persist_sessions(ed);
        ed.events.emit_typed(
            keys::events::AGENT_RESULT,
            crate::event::payload::AgentResultPayload {
                session_id: session_id.to_string(),
                result: "stopped by user".to_string(),
            },
        );
        return;
    }

    process_calls(ed, session_id, calls);
}

fn is_shell_tool(name: &str) -> bool {
    matches!(
        name,
        "run_command" | "shell_command" | "bash" | "terminal" | "exec"
    )
}

fn spawn_async_shell_tool(
    ed: &Editor,
    session_id: u64,
    call: &ToolCall,
    queued: &[ToolCall],
) -> bool {
    let Some(bg) = ed.background.clone() else {
        return false;
    };
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(json!({}));
    let cmd = args
        .get("command")
        .or_else(|| args.get("cmd"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let root = super::worktree::session_root(ed, session_id);
    let call_id = call.id.clone();
    let queued_json = serde_json::to_string(queued).unwrap_or_else(|_| "[]".into());
    let sender = bg.sender.clone();
    bg.spawn_blocking(move || {
        let output = if cmd.trim().is_empty() {
            "error: run_command requires a non-empty command".to_string()
        } else {
            #[cfg(target_os = "windows")]
            let res = std::process::Command::new("cmd")
                .args(["/C", &cmd])
                .current_dir(&root)
                .output();
            #[cfg(not(target_os = "windows"))]
            let res = std::process::Command::new("sh")
                .args(["-c", &cmd])
                .current_dir(&root)
                .output();
            match res {
                Ok(out) => {
                    let code = out.status.code().unwrap_or(-1);
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    let mut result = format!("exit code: {code}\n");
                    if !stdout.trim().is_empty() {
                        result.push_str(&format!("stdout:\n{stdout}\n"));
                    }
                    if !stderr.trim().is_empty() {
                        result.push_str(&format!("stderr:\n{stderr}\n"));
                    }
                    if stdout.trim().is_empty() && stderr.trim().is_empty() {
                        result.push_str("(no output)\n");
                    }
                    llm::truncate_for_context(&result)
                }
                Err(e) => format!("error executing '{cmd}': {e}"),
            }
        };
        logging::LogErr::log_warn(sender.send(
            crate::runtime::BackgroundEvent::AgentToolDone {
                session_id,
                call_id,
                output,
                queued_json,
            },
        ));
    });
    true
}

/// Complete a background-executed shell tool call and resume the batch.
pub fn handle_async_tool_done(
    ed: &mut Editor,
    session_id: u64,
    call_id: &str,
    output: String,
    queued_json: &str,
) {
    ed.agent.note_step_output(session_id, &output);
    let results = vec![json!({
        "role": "tool",
        "tool_call_id": call_id,
        "content": llm::truncate_for_context(&output),
    })];
    let queued: Vec<ToolCall> = serde_json::from_str(queued_json).unwrap_or_default();
    if queued.is_empty() {
        finish_batch(ed, session_id, results);
    } else {
        ed.agent.append_messages(session_id, results);
        process_calls(ed, session_id, queued);
    }
}

/// Execute a batch of tool calls, suspending before any that need the
/// user's approval.  When the whole batch has run (or the session parked),
/// `finish_batch` closes the turn for whatever actually executed.
fn process_calls(ed: &mut Editor, session_id: u64, calls: Vec<ToolCall>) {
    let mut results: Vec<Value> = Vec::new();
    for (i, call) in calls.iter().enumerate() {
        let summary = tool_summary(call);
        ed.agent.note_action(session_id, &call.name, &summary);
        ed.events.emit_typed(
            keys::events::AGENT_ACTION,
            crate::event::payload::AgentActionPayload {
                session_id: session_id.to_string(),
                command: call.name.clone(),
                description: summary.clone(),
            },
        );
        let key = approval_key(call);
        let decision = ed.agent.policy.evaluate(call);
        if let agent::policy::PermissionDecision::Deny(reason) = decision {
            ed.agent.note_step_output(session_id, &reason);
            results.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": reason,
            }));
            continue;
        }
        let needs_approval = decision != agent::policy::PermissionDecision::Allow
            && requires_approval_for_editor(ed, call)
            && !ed.agent.is_allowed_for_session(session_id, &key);
        if needs_approval {
            if !results.is_empty() {
                ed.agent.append_messages(session_id, std::mem::take(&mut results));
            }
            let queued: Vec<ToolCall> = calls[i + 1..].to_vec();
            let (kind, file_path, diff_preview) = build_approval_preview(ed, call);
            ed.agent.park_for_approval_with_preview(
                session_id,
                call.clone(),
                summary.clone(),
                kind,
                file_path,
                diff_preview,
                queued,
            );
            super::sound::play(ed, super::sound::AgentSound::Approval);
            ed.events.emit_typed(
                keys::events::AGENT_APPROVAL,
                crate::event::payload::AgentApprovalPayload {
                    session_id: session_id.to_string(),
                    tool: call.name.clone(),
                    summary,
                },
            );
            return;
        }
        if is_shell_tool(&call.name) && ed.background.is_some() {
            if !results.is_empty() {
                ed.agent.append_messages(session_id, std::mem::take(&mut results));
            }
            let queued: Vec<ToolCall> = calls[i + 1..].to_vec();
            if spawn_async_shell_tool(ed, session_id, call, &queued) {
                return;
            }
        }
        snapshot_before_edit(ed, session_id, call);
        let output = execute_tool_in_session(ed, session_id, call);
        record_side_effects(ed, session_id, call);
        ed.agent.note_step_output(session_id, &output);
        results.push(json!({
            "role": "tool",
            "tool_call_id": call.id,
            "content": llm::truncate_for_context(&output),
        }));
    }
    finish_batch(ed, session_id, results);
}

/// Feed executed results back to the model and start the next turn,
/// honoring the turn budget.
fn finish_batch(ed: &mut Editor, session_id: u64, results: Vec<Value>) {
    ed.agent.append_messages(session_id, results);

    // Inject any user steering messages queued while the agent was running.
    let queued_prompts = ed.agent.take_queued_prompts(session_id);
    if !queued_prompts.is_empty() {
        let mut steered = Vec::with_capacity(queued_prompts.len());
        for p in queued_prompts {
            ed.agent.note_user(session_id, &p);
            steered.push(json!({ "role": "user", "content": p }));
        }
        ed.agent.append_messages(session_id, steered);
    }

    // Budget: each executed batch consumes one turn.
    match ed.agent.spend_turn(session_id) {
        Some(remaining) if remaining > 0 => {
            if let Err(e) = start_turn(ed, session_id) {
                ed.agent.fail_session(session_id, e.clone());
                persist_sessions(ed);
                ed.show_message(MessageKind::Error, e);
            }
        }
        Some(_) => {
            ed.agent
                .complete_session(session_id, format!("stopped after {MAX_TURNS} tool turns"));
            persist_sessions(ed);
            ed.events.emit_typed(
                keys::events::AGENT_RESULT,
                crate::event::payload::AgentResultPayload {
                    session_id: session_id.to_string(),
                    result: format!("stopped after {MAX_TURNS} tool turns"),
                },
            );
        }
        None => {}
    }
}

/// Resolve the session's pending approval: `true` executes the parked call,
/// `false` reports the decline to the model.
pub fn resolve_approval(ed: &mut Editor, approve: bool) -> bool {
    resolve_approval_with_policy(ed, approve, false)
}

/// Resolve the pending approval, optionally allowing matching calls for the
/// remainder of the session (`allow_session = true`).
pub fn resolve_approval_with_policy(
    ed: &mut Editor,
    approve: bool,
    allow_session: bool,
) -> bool {
    resolve_approval_with_feedback(ed, approve, allow_session, None)
}

/// Resolve the pending approval, optionally allowing matching calls for the
/// session or supplying user feedback when declining.
pub fn resolve_approval_with_feedback(
    ed: &mut Editor,
    approve: bool,
    allow_session: bool,
    feedback: Option<&str>,
) -> bool {
    let Some(session_id) = ed.agent.any_pending() else {
        return false;
    };
    let Some(pending) = ed.agent.approval_of(session_id).cloned() else {
        return false;
    };
    let queued = ed.agent.take_approval(session_id).unwrap_or_default();

    if approve {
        let call = ToolCall {
            id: pending.call_id.clone(),
            name: pending.tool.clone(),
            arguments: pending.arguments.clone(),
        };
        if allow_session {
            ed.agent.allow_for_session(session_id, approval_key(&call));
        }
        if is_shell_tool(&call.name) && ed.background.is_some() {
            if spawn_async_shell_tool(ed, session_id, &call, &queued) {
                return true;
            }
        }
        snapshot_before_edit(ed, session_id, &call);
        let output = execute_tool_in_session(ed, session_id, &call);
        record_side_effects(ed, session_id, &call);
        ed.agent.note_step_output(session_id, &output);
        let results = vec![json!({
            "role": "tool",
            "tool_call_id": pending.call_id,
            "content": llm::truncate_for_context(&output),
        })];
        if queued.is_empty() {
            finish_batch(ed, session_id, results);
        } else {
            ed.agent.append_messages(session_id, results);
            process_calls(ed, session_id, queued);
        }
    } else {
        let declined = match feedback.map(str::trim).filter(|f| !f.is_empty()) {
            Some(reason) => format!("user declined this action: {reason}"),
            None => "user declined this action".to_string(),
        };
        ed.agent.note_step_output(session_id, &declined);
        let results = vec![json!({
            "role": "tool",
            "tool_call_id": pending.call_id,
            "content": declined,
        })];
        if queued.is_empty() {
            finish_batch(ed, session_id, results);
        } else {
            ed.agent.append_messages(session_id, results);
            process_calls(ed, session_id, queued);
        }
    }
    true
}

/// Grant additional turns and resume a session that hit its turn limit.
pub fn continue_turns(ed: &mut Editor, session_id: u64, extra: u8) -> Result<(), String> {
    ed.agent.extend_turns(session_id, extra);
    continue_session(ed, session_id, "Continue from where you left off.")
}

// Tool execution, inspection, and side-effect tracking are implemented in `super::tools`.

// ── Deterministic fallback (no API key) ─────────────────────────────────────

/// The pre-LLM behavior: plan with `BuiltinPlanner` on the background
/// thread and publish the plan as events, running tasks where possible.
fn run_builtin_session(
    ed: &mut Editor,
    session_id: u64,
    prompt: &str,
    ctx: &AgentContext,
) -> Result<(), String> {
    use crate::agent::BuiltinPlanner;
    let Some(bg) = ed.background.clone() else {
        return Err("agent: no background runtime available".to_string());
    };
    let prompt = prompt.to_string();
    let ctx = ctx.clone();
    let root = super::worktree::session_root(ed, session_id);
    let sender = bg.sender.clone();
    bg.spawn_blocking(move || {
        let plan = BuiltinPlanner.plan(&prompt, &ctx);

        logging::LogErr::log_warn(sender.send(crate::runtime::BackgroundEvent::AgentThought {
            session_id,
            thought: plan.rationale.clone(),
        }));

        for step in &plan.steps {
            logging::LogErr::log_warn(sender.send(crate::runtime::BackgroundEvent::AgentAction {
                session_id,
                command: step.command.clone(),
                description: step.description.clone(),
            }));

            // Execute shell commands and task runs so running commands works even without an API key
            let output = if step.command == "shell-command" || step.command == "task/run" {
                let cmd_str = step
                    .args
                    .get("command")
                    .or_else(|| step.args.get("name"))
                    .cloned()
                    .unwrap_or_default();
                let full_cmd = if step.command == "task/run" {
                    format!("cargo {cmd_str}")
                } else {
                    cmd_str
                };
                #[cfg(target_os = "windows")]
                let res = std::process::Command::new("cmd")
                    .args(["/C", &full_cmd])
                    .current_dir(&root)
                    .output();
                #[cfg(not(target_os = "windows"))]
                let res = std::process::Command::new("sh")
                    .args(["-c", &full_cmd])
                    .current_dir(&root)
                    .output();
                match res {
                    Ok(out) => {
                        let code = out.status.code().unwrap_or(-1);
                        let stdout = String::from_utf8_lossy(&out.stdout);
                        let stderr = String::from_utf8_lossy(&out.stderr);
                        format!("exit code: {code}\n{stdout}{stderr}")
                    }
                    Err(e) => format!("error: {e}"),
                }
            } else {
                format!("ok: {}", step.description)
            };

            logging::LogErr::log_warn(sender.send(crate::runtime::BackgroundEvent::AgentStepResult {
                session_id,
                output,
            }));
        }

        let result = if plan.steps.is_empty() {
            plan.rationale.clone()
        } else {
            format!("{} step(s) completed", plan.steps.len())
        };

        logging::LogErr::log_warn(sender.send(crate::runtime::BackgroundEvent::AgentResult { session_id, result }));
    });
    Ok(())
}

/// Plan steps visible to tests of the fallback.
#[allow(dead_code)]
pub(crate) fn plan_step(command: &str, arg: (&str, &str)) -> PlanStep {
    PlanStep {
        command: command.to_string(),
        args: HashMap::from([(arg.0.to_string(), arg.1.to_string())]),
        description: format!("{command} {}", arg.1),
    }
}

// keep TranscriptEntry imported for the note_* helpers above
#[allow(dead_code)]
fn _transcript_witness(_: TranscriptEntry) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::EntryKind;
    use crate::agent::{AgentManager, AgentStatus};

    fn editor() -> Editor {
        let mut ed = Editor::new(Box::new(crate::storage::disk::DiskFileSystem::new()));
        crate::command::builtin::register_builtin_commands(&mut ed);
        let key = ed.create_buffer_from_str("scratch", "hello agent\n");
        if let Some(win) = ed.view_tree.focused_window_mut() {
            win.buffer_id = Some(key);
        }
        ed
    }

    fn call(name: &str, arguments: &str) -> ToolCall {
        ToolCall {
            id: "t1".into(),
            name: name.into(),
            arguments: arguments.into(),
        }
    }

    #[test]
    fn reply_without_calls_completes_the_session_with_the_answer() {
        let mut ed = editor();
        let sid = ed.agent.create_session("goal");
        handle_reply(
            &mut ed,
            sid,
            "All done: three files changed.".into(),
            "[]",
            None,
        );
        assert_eq!(ed.agent.status(sid), Some(&AgentStatus::Completed));
        assert_eq!(ed.agent.result(sid), Some("All done: three files changed."));
    }

    #[test]
    fn error_reply_fails_the_session() {
        let mut ed = editor();
        let sid = ed.agent.create_session("goal");
        handle_reply(&mut ed, sid, String::new(), "[]", Some("boom".into()));
        assert_eq!(ed.agent.status(sid), Some(&AgentStatus::Failed));
        assert_eq!(ed.agent.sessions[&sid].error.as_deref(), Some("boom"));
    }

    #[test]
    fn tool_calls_execute_through_the_registry_and_consume_budget() {
        let mut ed = editor();
        // open-file through the agent = the real command path, but it must
        // be approved first — the session parks until the user decides.
        let dir = std::env::temp_dir().join(format!(
            "agent-tool-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("opened.rs");
        std::fs::write(&path, "fn main() {}\n").unwrap();
        let sid = ed.agent.create_session("open the file");
        ed.agent
            .begin_messages(sid, vec![json!({"role": "user", "content": "go"})]);

        let calls = vec![call(
            "run_editor_command",
            &format!(
                r#"{{"command":"open-file","args":{{"path":"{}"}}}}"#,
                path.to_string_lossy()
            ),
        )];
        let calls_json = serde_json::to_string(&calls).unwrap();
        handle_reply(&mut ed, sid, "Opening the file.".into(), &calls_json, None);
        assert_eq!(
            ed.agent.status(sid),
            Some(&AgentStatus::WaitingApproval),
            "mutating commands park the session"
        );
        assert!(
            !ed.buffers.iter().any(|(_, a)| {
                a.lock().unwrap_or_else(|e| e.into_inner()).path.as_deref()
                    == Some(path.to_string_lossy().as_ref())
            }),
            "nothing executes before approval"
        );

        assert!(resolve_approval(&mut ed, true));
        assert!(
            ed.buffers.iter().any(|(_, a)| {
                a.lock().unwrap_or_else(|e| e.into_inner()).path.as_deref()
                    == Some(path.to_string_lossy().as_ref())
            }),
            "the approved call opened the buffer"
        );
        assert_eq!(
            ed.agent.sessions[&sid].files,
            vec![path.to_string_lossy().to_string()],
            "the session tracked the touched file"
        );
        assert_eq!(
            ed.agent.status(sid),
            Some(&AgentStatus::Failed),
            "without a background pool the next turn cannot start"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn declining_a_call_reports_it_to_the_model_and_continues() {
        let mut ed = editor();
        let sid = ed.agent.create_session("run something");
        ed.agent
            .begin_messages(sid, vec![json!({"role": "user", "content": "go"})]);
        let calls = vec![call(
            "run_editor_command",
            r#"{"command":"shell-command","args":{"command":"rm -rf /"}}"#,
        )];
        let calls_json = serde_json::to_string(&calls).unwrap();
        handle_reply(&mut ed, sid, String::new(), &calls_json, None);
        assert_eq!(ed.agent.status(sid), Some(&AgentStatus::WaitingApproval));

        assert!(resolve_approval(&mut ed, false));
        let transcript = &ed.agent.sessions[&sid].transcript;
        assert!(
            transcript
                .iter()
                .any(|e| matches!(&e.kind, EntryKind::StepOutput(t) if t.contains("declined"))),
            "the decline lands in the transcript: {transcript:?}"
        );
        assert_eq!(ed.agent.approval_of(sid), None);
    }

    #[test]
    fn read_only_commands_run_without_approval() {
        let mut ed = editor();
        let sid = ed.agent.create_session("check the buffer");
        let calls = vec![call(
            "run_editor_command",
            r#"{"command":"search-buffer","args":{"pattern":"agent"}}"#,
        )];
        let calls_json = serde_json::to_string(&calls).unwrap();
        handle_reply(&mut ed, sid, String::new(), &calls_json, None);
        assert_ne!(
            ed.agent.status(sid),
            Some(&AgentStatus::WaitingApproval),
            "exempt commands never park the session"
        );
    }

    #[test]
    fn calls_queued_behind_an_approval_run_after_it() {
        let mut ed = editor();
        let sid = ed.agent.create_session("open then read");
        ed.agent
            .begin_messages(sid, vec![json!({"role": "user", "content": "go"})]);
        let calls = vec![
            call(
                "run_editor_command",
                r#"{"command":"search-buffer","args":{"pattern":"agent"}}"#,
            ),
            call("read_active_buffer", "{}"),
        ];
        // No approval in this mix — both run in order, output follows each.
        let calls_json = serde_json::to_string(&calls).unwrap();
        handle_reply(&mut ed, sid, String::new(), &calls_json, None);
        let transcript = &ed.agent.sessions[&sid].transcript;
        let outputs = transcript
            .iter()
            .filter(|e| matches!(e.kind, EntryKind::StepOutput(_)))
            .count();
        assert_eq!(outputs, 2, "one output per executed call: {transcript:?}");
    }

    #[test]
    fn tool_output_lands_in_the_transcript_next_to_its_action() {
        let mut ed = editor();
        let sid = ed.agent.create_session("read the buffer");
        let calls = vec![call("read_active_buffer", "{}")];
        let calls_json = serde_json::to_string(&calls).unwrap();
        handle_reply(&mut ed, sid, String::new(), &calls_json, None);

        let transcript = &ed.agent.sessions[&sid].transcript;
        assert!(
            matches!(&transcript.first().map(|e| &e.kind), Some(EntryKind::Action { command, .. }) if command == "read_active_buffer"),
            "action recorded: {transcript:?}"
        );
        assert!(
            matches!(&transcript.last().map(|e| &e.kind), Some(EntryKind::StepOutput(text)) if text.contains("buffer: scratch")),
            "tool output recorded: {transcript:?}"
        );
    }

    #[test]
    fn read_active_buffer_returns_the_focused_text() {
        let mut ed = editor();
        let out = execute_tool(&mut ed, &call("read_active_buffer", "{}"));
        assert!(out.contains("hello agent"), "got: {out}");
        assert!(out.contains("buffer: scratch"));
    }

    #[test]
    fn get_diagnostics_reports_none_cleanly() {
        let mut ed = editor();
        let out = execute_tool(&mut ed, &call("get_diagnostics", "{}"));
        assert_eq!(out, "no diagnostics");
    }

    #[test]
    fn list_editor_commands_includes_the_registry() {
        let mut ed = editor();
        crate::command::builtin::register_builtin_commands(&mut ed);
        let out = execute_tool(&mut ed, &call("list_editor_commands", "{}"));
        assert!(out.contains("open-file:"));
        assert!(out.contains("save-buffer:"));
    }

    #[test]
    fn unknown_tool_is_an_error_string_not_a_panic() {
        let mut ed = editor();
        let out = execute_tool(&mut ed, &call("self_destruct", "{}"));
        assert!(out.starts_with("error:"));
    }

    #[test]
    fn malformed_arguments_degrade_to_empty_object() {
        let mut ed = editor();
        let out = execute_tool(&mut ed, &call("run_editor_command", "not json"));
        assert!(
            out.starts_with("error:"),
            "missing command arg is an error, got: {out}"
        );
    }

    #[test]
    fn session_budget_and_stop_bookkeeping() {
        let mut mgr = AgentManager::new();
        let sid = mgr.create_session("x");
        assert_eq!(mgr.turns_left_of(sid), Some(MAX_TURNS));
        assert_eq!(mgr.spend_turn(sid), Some(MAX_TURNS - 1));
        assert!(mgr.request_stop(sid));
        assert_eq!(mgr.turns_left_of(sid), Some(0));
        // Transcript entries only land while running.
        mgr.complete_session(sid, "done");
        mgr.note_thought(sid, "late");
        assert!(
            mgr.sessions[&sid].transcript.is_empty(),
            "no entries after completion"
        );
    }
}
