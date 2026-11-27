//! Shared agent/LLM vocabulary: tool schema, system prompt, context
//! shaping, and response-size guards.  Protocol-specific request building
//! and parsing live in `translate`; provider knowledge lives in `registry`
//! and `providers`.

use serde_json::{Value, json};

pub const MAX_BUFFER_CONTEXT_CHARS: usize = 8_000;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

pub fn tools_schema() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "run_command",
                "description": "Run a shell/terminal command in the project root directory. Returns exit code, stdout, and stderr.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": "The exact shell command line to execute (e.g. 'cargo test', 'git status', 'ls -la')."
                        }
                    },
                    "required": ["command"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read the text contents of a file in the workspace.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Path to the file relative to the project root or absolute."
                        },
                        "start_line": {
                            "type": "integer",
                            "description": "Optional 1-based start line number to begin reading from."
                        },
                        "line_count": {
                            "type": "integer",
                            "description": "Optional maximum number of lines to read."
                        }
                    },
                    "required": ["path"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Write or overwrite a file in the workspace with new content.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Path to the file relative to the project root or absolute."
                        },
                        "content": {
                            "type": "string",
                            "description": "The full content to write to the file."
                        }
                    },
                    "required": ["path", "content"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "edit_file",
                "description": "Replace a specific target text block in a file with new replacement text. Fails if target appears multiple times unless replace_all is true.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Path to the file relative to the project root or absolute."
                        },
                        "target": {
                            "type": "string",
                            "description": "The exact existing text to replace."
                        },
                        "replacement": {
                            "type": "string",
                            "description": "The new replacement text."
                        },
                        "replace_all": {
                            "type": "boolean",
                            "description": "Optional. Replace every occurrence of target instead of requiring a unique match."
                        }
                    },
                    "required": ["path", "target", "replacement"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "grep_search",
                "description": "Search workspace files for a text or regex pattern (respects .gitignore and skips build directories). Read-only, no approval required.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "pattern": {
                            "type": "string",
                            "description": "Text or regex pattern to search for."
                        },
                        "path": {
                            "type": "string",
                            "description": "Optional subdirectory or file relative to project root (defaults to '.')."
                        },
                        "case_insensitive": {
                            "type": "boolean",
                            "description": "Optional case-insensitive matching."
                        }
                    },
                    "required": ["pattern"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "find_files",
                "description": "Find files in the workspace whose relative path matches a substring or glob pattern (e.g. '*.rs', 'agent'). Read-only, no approval required.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "pattern": {
                            "type": "string",
                            "description": "Filename/path glob or substring pattern."
                        },
                        "path": {
                            "type": "string",
                            "description": "Optional subdirectory relative to project root (defaults to '.')."
                        }
                    },
                    "required": ["pattern"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "workspace_diagnostics",
                "description": "Read compiler/LSP diagnostics (errors and warnings) across the entire workspace or for a specific file.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Optional file path filter."
                        }
                    },
                    "required": []
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "get_symbols",
                "description": "List indexed functions, structs, and symbols in the workspace (optionally filtered by query).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "Optional case-insensitive symbol name filter."
                        }
                    },
                    "required": []
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "todo_write",
                "description": "Create or update the live structured checklist of steps for the current task.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "todos": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "id": { "type": "string" },
                                    "content": { "type": "string" },
                                    "status": {
                                        "type": "string",
                                        "enum": ["pending", "in_progress", "completed"]
                                    }
                                },
                                "required": ["id", "content", "status"]
                            }
                        }
                    },
                    "required": ["todos"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "spawn_subagent",
                "description": "Delegate a focused read-only codebase research task to a subagent and receive its summary.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "role": {
                            "type": "string",
                            "description": "Short role title (e.g. 'Auth Researcher')."
                        },
                        "prompt": {
                            "type": "string",
                            "description": "Clear research question and what to return."
                        }
                    },
                    "required": ["role", "prompt"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_directory",
                "description": "List files and directories at a given path in the workspace.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Directory path relative to project root (defaults to '.')."
                        }
                    },
                    "required": []
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "read_active_buffer",
                "description": "Read the text of the currently focused buffer (truncated).",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "get_diagnostics",
                "description": "Read the current diagnostics (errors/warnings) for the focused buffer.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_editor_commands",
                "description": "List the editor commands available to run_editor_command.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "run_editor_command",
                "description": "Run an editor command, e.g. {\"command\":\"open-file\",\"args\":{\"path\":\"src/main.rs\"}} or {\"command\":\"save-buffer\"}.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string" },
                        "args": {
                            "type": "object",
                            "description": "String-valued command arguments; omit for commands without arguments.",
                            "additionalProperties": { "type": "string" }
                        }
                    },
                    "required": ["command"]
                }
            }
        }
    ])
}

pub fn tools_schema_for_mode(mode: crate::types::AgentMode) -> Value {
    tools_schema_with_custom(mode, &[])
}

pub fn tools_schema_with_custom(
    mode: crate::types::AgentMode,
    custom_tools: &[crate::types::CustomToolSpec],
) -> Value {
    let all = tools_schema();
    let mut list: Vec<Value> = match mode {
        crate::types::AgentMode::Agent => all.as_array().cloned().unwrap_or_default(),
        crate::types::AgentMode::Ask | crate::types::AgentMode::Plan => {
            let read_only = [
                "read_file",
                "list_directory",
                "grep_search",
                "find_files",
                "read_active_buffer",
                "get_diagnostics",
                "workspace_diagnostics",
                "get_symbols",
                "todo_write",
                "spawn_subagent",
                "list_editor_commands",
            ];
            all.as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|t| {
                    t.pointer("/function/name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| read_only.contains(&n))
                })
                .collect()
        }
    };
    for ct in custom_tools {
        if mode != crate::types::AgentMode::Agent && ct.requires_approval {
            continue;
        }
        let params: Value = serde_json::from_str(&ct.parameters_json)
            .unwrap_or_else(|_| json!({ "type": "object", "properties": {} }));
        list.push(json!({
            "type": "function",
            "function": {
                "name": ct.name,
                "description": ct.description,
                "parameters": params,
            }
        }));
    }
    Value::Array(list)
}

pub fn system_prompt_for_mode(mode: crate::types::AgentMode) -> String {
    match mode {
        crate::types::AgentMode::Agent => system_prompt(),
        crate::types::AgentMode::Ask => {
            "You are Magma's built-in coding assistant in Ask (read-only) mode. \
             Answer the user's questions accurately by reading files, buffers, and diagnostics. \
             Do not claim to modify files or execute shell commands. Keep answers concise and \
             format code snippets in fenced markdown code blocks."
                .to_string()
        }
        crate::types::AgentMode::Plan => {
            "You are Magma's built-in coding architect in Plan mode. \
             Inspect the codebase using read-only tools and produce a clear, numbered, \
             actionable implementation plan listing the exact files to change and why. \
             Do not claim to have modified any files yet — the user will click Execute Plan \
             to transition into Agent mode."
                .to_string()
        }
    }
}

pub fn system_prompt() -> String {
    "You are Magma's built-in intelligent coding agent. You collaborate with \
     the user using a realistic development workflow: exploring files, making \
     targeted edits, running shell/build commands to verify changes, and \
     inspecting diagnostics.\n\
     \n\
     Available tools:\n\
     - run_command: Run terminal/shell commands (e.g. cargo check, cargo test, git status, etc.). \
       Returns real stdout, stderr, and exit codes.\n\
     - read_file: Read workspace file content with line numbers.\n\
     - write_file: Write or overwrite full file content.\n\
     - edit_file: Perform precise search-and-replace edits in files.\n\
     - list_directory: Inspect files and directories in the project.\n\
     - read_active_buffer: Inspect the editor's currently focused buffer.\n\
     - get_diagnostics: Check compiler/LSP errors and warnings.\n\
     - run_editor_command: Dispatch editor actions (open-file, save-buffer, etc.).\n\
     \n\
     Always verify your changes by running tests or checks when appropriate. \
     Actions that modify files or execute shell commands require the user's \
     approval — never assume an unapproved action executed. Report concisely what you did."
        .to_string()
}

pub fn context_message(ctx: &crate::types::AgentContext) -> String {
    format!(
        "Editor context for this session:\n\n{}",
        ctx.to_prompt_string()
    )
}

pub fn truncate_for_context(text: &str) -> String {
    if text.chars().count() <= MAX_BUFFER_CONTEXT_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(MAX_BUFFER_CONTEXT_CHARS).collect();
    format!("{cut}\n…[truncated]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_schema_has_function_definitions() {
        let tools = tools_schema();
        let arr = tools.as_array().unwrap();
        assert!(arr.len() >= 4);
        for t in arr {
            assert_eq!(t["type"], "function");
            assert!(t["function"]["name"].is_string());
            assert!(t["function"]["parameters"].is_object());
        }
    }

    #[test]
    fn truncation_keeps_prefix_and_marks_it() {
        let long = "x".repeat(MAX_BUFFER_CONTEXT_CHARS + 100);
        let cut = truncate_for_context(&long);
        assert!(cut.contains("…[truncated]"));
        assert!(cut.chars().count() < long.chars().count());
        assert_eq!(truncate_for_context("short"), "short");
    }
}
