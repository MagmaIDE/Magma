//! IME preedit / commit / cancel commands.

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::state::Editor;

use super::helpers::{emit_cursor_moved, get_current_buffer_id};

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "ime-preedit",
        "Update the active IME composition preedit text",
        vec![
            ArgSpec::new("text", ArgType::String),
            ArgSpec::optional("cursor_start", ArgType::Integer, ArgValue::Integer(-1)),
            ArgSpec::optional("cursor_end", ArgType::Integer, ArgValue::Integer(-1)),
        ],
        |editor, args| {
            let text = args
                .get("text")
                .and_then(|a| a.as_string())
                .unwrap_or_default()
                .to_string();
            let cs = args
                .get("cursor_start")
                .and_then(|a| a.as_integer())
                .unwrap_or(-1);
            let ce = args
                .get("cursor_end")
                .and_then(|a| a.as_integer())
                .unwrap_or(-1);
            let range = if cs >= 0 && ce >= cs {
                Some((cs as usize, ce as usize))
            } else {
                None
            };
            editor.ime.set_preedit(text, range);
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "ime-commit",
        "Commit composed IME text into the focused buffer and clear preedit",
        vec![ArgSpec::new("text", ArgType::String)],
        |editor, args| {
            let text = args
                .get("text")
                .and_then(|a| a.as_string())
                .unwrap_or_default()
                .to_string();
            editor.ime.clear();
            if !text.is_empty() {
                let buf_id = get_current_buffer_id(editor);
                if let Some(view) = editor.view_of_buffer_mut(buf_id) {
                    let pos = view.cursor_offset();
                    view.insert(pos, &text);
                    view.set_cursor(pos + text.len());
                }
                emit_cursor_moved(editor);
            }
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "ime-cancel",
        "Cancel the active IME composition without inserting text",
        vec![],
        |editor, _args| {
            editor.ime.clear();
            editor.frame_dirty = true;
            Ok(())
        },
    );
}
