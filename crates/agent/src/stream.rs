//! SSE streaming parser for OpenAI-compatible and Anthropic chat streams.
//!
//! Accumulates incremental text deltas (forwarding each chunk to `on_delta`)
//! and partial tool-call deltas into the same `(String, Vec<ToolCall>)` shape
//! returned by non-streaming `parse_reply`.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::llm::ToolCall;

/// Mutable accumulator for an OpenAI-compatible SSE stream.
#[derive(Default)]
pub struct OpenAiStreamAcc {
    pub content: String,
    pub thinking: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    calls: BTreeMap<usize, (String, String, String)>,
}

impl OpenAiStreamAcc {
    pub fn push_data(&mut self, data: &str, on_delta: &mut dyn FnMut(&str)) {
        self.push_data_with_thinking(data, on_delta, &mut |_| {});
    }

    pub fn push_data_with_thinking(
        &mut self,
        data: &str,
        on_delta: &mut dyn FnMut(&str),
        on_thinking: &mut dyn FnMut(&str),
    ) {
        if data == "[DONE]" {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            return;
        };
        if let Some(usage) = v.get("usage") {
            if let Some(i) = usage.get("prompt_tokens").and_then(Value::as_u64) {
                self.input_tokens = i;
            }
            if let Some(o) = usage.get("completion_tokens").and_then(Value::as_u64) {
                self.output_tokens = o;
            }
        }
        let Some(delta) = v.pointer("/choices/0/delta") else {
            return;
        };
        if let Some(reason) = delta
            .get("reasoning_content")
            .or_else(|| delta.get("reasoning"))
            .and_then(Value::as_str)
            && !reason.is_empty()
        {
            self.thinking.push_str(reason);
            on_thinking(reason);
        }
        if let Some(text) = delta.get("content").and_then(Value::as_str)
            && !text.is_empty()
        {
            self.content.push_str(text);
            on_delta(text);
        }
        if let Some(tcs) = delta.get("tool_calls").and_then(Value::as_array) {
            for tc in tcs {
                let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let entry = self.calls.entry(idx).or_default();
                if let Some(id) = tc.get("id").and_then(Value::as_str) {
                    entry.0.push_str(id);
                }
                if let Some(name) = tc.pointer("/function/name").and_then(Value::as_str) {
                    entry.1.push_str(name);
                }
                if let Some(args) = tc.pointer("/function/arguments").and_then(Value::as_str) {
                    entry.2.push_str(args);
                }
            }
        }
    }

    pub fn finish(self) -> (String, Vec<ToolCall>) {
        let calls = self
            .calls
            .into_iter()
            .filter(|(_, (_, name, _))| !name.is_empty())
            .map(|(idx, (id, name, arguments))| ToolCall {
                id: if id.is_empty() {
                    format!("call_{idx}")
                } else {
                    id
                },
                name,
                arguments: if arguments.is_empty() {
                    "{}".to_string()
                } else {
                    arguments
                },
            })
            .collect();
        (self.content, calls)
    }
}

/// Mutable accumulator for an Anthropic Messages SSE stream.
#[derive(Default)]
pub struct AnthropicStreamAcc {
    pub content: String,
    pub thinking: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    calls: BTreeMap<usize, (String, String, String)>,
}

impl AnthropicStreamAcc {
    pub fn push_data(&mut self, data: &str, on_delta: &mut dyn FnMut(&str)) {
        self.push_data_with_thinking(data, on_delta, &mut |_| {});
    }

    pub fn push_data_with_thinking(
        &mut self,
        data: &str,
        on_delta: &mut dyn FnMut(&str),
        on_thinking: &mut dyn FnMut(&str),
    ) {
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            return;
        };
        let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "message_start" => {
                if let Some(i) = v
                    .pointer("/message/usage/input_tokens")
                    .and_then(Value::as_u64)
                {
                    self.input_tokens = i;
                }
            }
            "message_delta" => {
                if let Some(o) = v.pointer("/usage/output_tokens").and_then(Value::as_u64) {
                    self.output_tokens = o;
                }
            }
            "content_block_start" => {
                let idx = v.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(cb) = v.get("content_block")
                    && cb.get("type").and_then(Value::as_str) == Some("tool_use")
                {
                    let id = cb
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let name = cb
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    self.calls.insert(idx, (id, name, String::new()));
                }
            }
            "content_block_delta" => {
                let idx = v.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let Some(delta) = v.get("delta") else { return };
                match delta.get("type").and_then(Value::as_str) {
                    Some("thinking_delta") => {
                        if let Some(th) = delta.get("thinking").and_then(Value::as_str)
                            && !th.is_empty()
                        {
                            self.thinking.push_str(th);
                            on_thinking(th);
                        }
                    }
                    Some("text_delta") => {
                        if let Some(text) = delta.get("text").and_then(Value::as_str)
                            && !text.is_empty()
                        {
                            self.content.push_str(text);
                            on_delta(text);
                        }
                    }
                    Some("input_json_delta") => {
                        if let Some(partial) = delta.get("partial_json").and_then(Value::as_str)
                            && let Some(entry) = self.calls.get_mut(&idx)
                        {
                            entry.2.push_str(partial);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn finish(self) -> (String, Vec<ToolCall>) {
        let calls = self
            .calls
            .into_iter()
            .filter(|(_, (_, name, _))| !name.is_empty())
            .map(|(idx, (id, name, arguments))| ToolCall {
                id: if id.is_empty() {
                    format!("toolu_{idx}")
                } else {
                    id
                },
                name,
                arguments: if arguments.is_empty() {
                    "{}".to_string()
                } else {
                    arguments
                },
            })
            .collect();
        (self.content, calls)
    }
}

/// Inject `"stream": true` into a serialized JSON request body.
pub fn with_stream_flag(body: &str) -> Option<String> {
    with_stream_flag_for(body, false)
}

/// Inject `"stream": true` (and `stream_options.include_usage` for OpenAI-compatible APIs).
pub fn with_stream_flag_for(body: &str, is_anthropic: bool) -> Option<String> {
    let mut v: Value = serde_json::from_str(body).ok()?;
    let obj = v.as_object_mut()?;
    obj.insert("stream".into(), Value::Bool(true));
    if !is_anthropic {
        obj.insert(
            "stream_options".into(),
            serde_json::json!({ "include_usage": true }),
        );
    }
    Some(v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_sse_accumulates_text_and_tool_calls() {
        let mut acc = OpenAiStreamAcc::default();
        let mut chunks = Vec::new();
        acc.push_data(
            r#"{"choices":[{"delta":{"content":"Hello "}}]}"#,
            &mut |c| chunks.push(c.to_string()),
        );
        acc.push_data(r#"{"choices":[{"delta":{"content":"world"}}]}"#, &mut |c| {
            chunks.push(c.to_string())
        });
        acc.push_data(
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"read_file","arguments":"{\"path\":"}}]}}]}"#,
            &mut |c| chunks.push(c.to_string()),
        );
        acc.push_data(
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a.rs\"}"}}]}}]}"#,
            &mut |c| chunks.push(c.to_string()),
        );
        acc.push_data("[DONE]", &mut |_| {});

        assert_eq!(chunks, vec!["Hello ", "world"]);
        let (text, calls) = acc.finish();
        assert_eq!(text, "Hello world");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "read_file");
        assert_eq!(calls[0].arguments, r#"{"path":"a.rs"}"#);
    }

    #[test]
    fn anthropic_sse_accumulates_text_and_tool_use() {
        let mut acc = AnthropicStreamAcc::default();
        let mut chunks = Vec::new();
        acc.push_data(
            r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi!"}}"#,
            &mut |c| chunks.push(c.to_string()),
        );
        acc.push_data(
            r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t1","name":"list_directory"}}"#,
            &mut |_| {},
        );
        acc.push_data(
            r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\".\"}"}}"#,
            &mut |_| {},
        );
        assert_eq!(chunks, vec!["Hi!"]);
        let (text, calls) = acc.finish();
        assert_eq!(text, "Hi!");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "t1");
        assert_eq!(calls[0].name, "list_directory");
    }
}
