//! Extended LSP commands: call/type hierarchy, code lens, document highlight,
//! selection range, linked editing, pull diagnostics, and workspace/executeCommand.

use crate::command::args::{ArgSpec, ArgType};
use crate::state::Editor;

use super::helpers::get_current_buffer_id;

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    for (name, desc, method) in [
        (
            "lsp-call-hierarchy",
            "Request call hierarchy at cursor",
            "textDocument/prepareCallHierarchy",
        ),
        (
            "lsp-type-hierarchy",
            "Request type hierarchy at cursor",
            "textDocument/prepareTypeHierarchy",
        ),
        (
            "lsp-document-highlight",
            "Highlight occurrences of symbol at cursor",
            "textDocument/documentHighlight",
        ),
        (
            "lsp-linked-editing",
            "Request linked editing ranges at cursor",
            "textDocument/linkedEditingRange",
        ),
    ] {
        cmds.register_fn(name, desc, vec![], move |editor, _| {
            send_pos_request(editor, method)
        });
    }

    cmds.register_fn(
        "lsp-code-lens",
        "Request code lenses for the current buffer",
        vec![],
        |editor, _| {
            let (server, uri, buf_key, rev) = active_doc(editor)?;
            server.code_lens(&uri, buf_key, rev);
            Ok(())
        },
    );

    cmds.register_fn(
        "lsp-selection-range",
        "Request smart selection expansion ranges at cursor",
        vec![],
        |editor, _| {
            let (server, uri, line, col, buf_key, rev) = active_pos(editor)?;
            server.selection_range(&uri, &[(line, col)], buf_key, rev);
            Ok(())
        },
    );

    cmds.register_fn(
        "lsp-pull-diagnostics",
        "Pull diagnostics for the current buffer (textDocument/diagnostic)",
        vec![],
        |editor, _| {
            let (server, uri, buf_key, rev) = active_doc(editor)?;
            server.pull_diagnostics(&uri, buf_key, rev);
            Ok(())
        },
    );

    cmds.register_fn(
        "lsp-execute-command",
        "Execute an LSP workspace/executeCommand on the active language server",
        vec![
            ArgSpec::new("command", ArgType::String),
            ArgSpec::optional(
                "arguments_json",
                ArgType::String,
                crate::command::args::ArgValue::String("[]".into()),
            ),
        ],
        |editor, args| {
            let command = args
                .get("command")
                .and_then(|a| a.as_string())
                .ok_or("command required")?;
            let raw_args = args
                .get("arguments_json")
                .and_then(|a| a.as_string())
                .unwrap_or("[]");
            let parsed: Vec<serde_json::Value> =
                serde_json::from_str(raw_args).map_err(|e| format!("invalid arguments_json: {e}"))?;
            let (server, _, _, _) = active_doc(editor)?;
            server.execute_command(command, parsed);
            Ok(())
        },
    );
}

fn active_doc(
    editor: &Editor,
) -> Result<(crate::semantic::lsp::LspHandle, String, usize, u64), String> {
    let buf_key = get_current_buffer_id(editor);
    let (path, rev) = {
        let arc = editor
            .buffers
            .get(buf_key)
            .ok_or("no active buffer")?;
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        (
            buf.path.clone().ok_or("buffer has no path")?,
            buf.revision(),
        )
    };
    let lang = editor
        .lsp
        .language_for_buffer(buf_key)
        .ok_or("no LSP server attached")?;
    let server = editor
        .lsp
        .get(&lang)
        .map(|s| (**s).clone())
        .ok_or("no LSP server attached")?;
    let uri = crate::semantic::lsp_proto::path_to_uri(&path);
    Ok((server, uri, buf_key, rev))
}

fn active_pos(
    editor: &Editor,
) -> Result<(crate::semantic::lsp::LspHandle, String, u32, u32, usize, u64), String> {
    let (server, uri, buf_key, rev) = active_doc(editor)?;
    let offset = editor
        .view_of_buffer(buf_key)
        .map(|v| v.cursor_offset())
        .unwrap_or(0);
    let (line, col) = {
        let arc = editor.buffers.get(buf_key).ok_or("no active buffer")?;
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        let (line, character) = buf.lsp_position(offset.min(buf.len()));
        (line as u32, character as u32)
    };
    Ok((server, uri, line, col, buf_key, rev))
}

fn send_pos_request(editor: &Editor, method: &str) -> Result<(), String> {
    let (server, uri, line, col, buf_key, rev) = active_pos(editor)?;
    match method {
        "textDocument/prepareCallHierarchy" => {
            server.prepare_call_hierarchy(&uri, line, col, buf_key, rev);
        }
        "textDocument/prepareTypeHierarchy" => {
            server.prepare_type_hierarchy(&uri, line, col, buf_key, rev);
        }
        "textDocument/documentHighlight" => {
            server.document_highlight(&uri, line, col, buf_key, rev);
        }
        "textDocument/linkedEditingRange" => {
            server.linked_editing_range(&uri, line, col, buf_key, rev);
        }
        _ => {}
    }
    Ok(())
}
