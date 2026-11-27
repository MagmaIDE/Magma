//! Agent background-event handlers — session bookkeeping and event-bus
//! publication of agent turns.

use crate::event::keys;
use crate::state::Editor;

use super::super::BackgroundEvent;

pub(super) fn handle(ed: &mut Editor, event: BackgroundEvent) {
    match event {
        BackgroundEvent::AgentThought {
            session_id,
            thought,
        } => {
            ed.agent.note_thought(session_id, &thought);
            ed.events.emit_typed(
                keys::events::AGENT_THOUGHT,
                crate::event::payload::AgentThoughtPayload {
                    session_id: session_id.to_string(),
                    thought,
                },
            );
        }
        BackgroundEvent::AgentAction {
            session_id,
            command,
            description,
        } => {
            ed.agent.note_action(session_id, &command, &description);
            ed.events.emit_typed(
                keys::events::AGENT_ACTION,
                crate::event::payload::AgentActionPayload {
                    session_id: session_id.to_string(),
                    command,
                    description,
                },
            );
        }
        BackgroundEvent::AgentStepResult { session_id, output } => {
            ed.agent.note_step_output(session_id, &output);
            ed.events.emit("agent-step-result", {
                let mut data = std::collections::HashMap::new();
                data.insert("session-id".to_string(), session_id.to_string());
                data.insert("output".to_string(), output);
                data
            });
        }
        BackgroundEvent::AgentStreamDelta { session_id, delta } => {
            ed.agent.append_stream_delta(session_id, &delta);
        }
        BackgroundEvent::AgentThinkingDelta { session_id, delta } => {
            ed.agent.append_thinking_delta(session_id, &delta);
        }
        BackgroundEvent::AgentToolDone {
            session_id,
            call_id,
            output,
            queued_json,
        } => {
            crate::agent::loop_::handle_async_tool_done(
                ed,
                session_id,
                &call_id,
                output,
                &queued_json,
            );
        }
        BackgroundEvent::AgentLlmReply {
            session_id,
            content,
            thinking,
            tool_calls_json,
            input_tokens,
            output_tokens,
            context_window,
            error,
        } => {
            if !thinking.trim().is_empty() {
                ed.agent.note_thinking(session_id, &thinking);
            }
            if input_tokens > 0 || output_tokens > 0 || context_window.is_some() {
                ed.agent
                    .record_usage(session_id, input_tokens, output_tokens, context_window);
            }
            crate::agent::loop_::handle_reply(ed, session_id, content, &tool_calls_json, error);
        }
        BackgroundEvent::AgentResult { session_id, result } => {
            ed.agent.complete_session(session_id, result.clone());
            crate::agent::sound::play(ed, crate::agent::sound::AgentSound::Completed);
            ed.events.emit_typed(
                keys::events::AGENT_RESULT,
                crate::event::payload::AgentResultPayload {
                    session_id: session_id.to_string(),
                    result,
                },
            );
        }
        BackgroundEvent::AgentError { session_id, error } => {
            ed.agent.fail_session(session_id, error.clone());
            crate::agent::sound::play(ed, crate::agent::sound::AgentSound::Error);
            ed.events.emit_typed(
                keys::events::AGENT_ERROR,
                crate::event::payload::AgentErrorPayload {
                    session_id: session_id.to_string(),
                    error,
                },
            );
        }
        BackgroundEvent::AgentAuthInstruction {
            provider,
            instruction,
        } => {
            crate::agent::connections::note_instruction(ed, &provider, instruction);
        }
        BackgroundEvent::AgentAuthResult {
            provider,
            ok,
            credential,
            error,
        } => {
            crate::agent::connections::note_auth_result(ed, &provider, ok, credential, error);
        }
        BackgroundEvent::AgentModels {
            provider,
            models,
            error,
        } => {
            crate::agent::connections::note_models(ed, &provider, models, error);
        }
        _ => {}
    }
}
