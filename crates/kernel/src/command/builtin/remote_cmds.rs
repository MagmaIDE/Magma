//! Remote workspace commands: SSH, Devcontainer, and WSL.

use crate::command::args::{ArgSpec, ArgType, ArgValue};
use crate::state::{Editor, MessageKind};

use super::helpers::get_current_buffer_id;

pub(super) fn register(editor: &mut Editor) {
    let cmds = &mut editor.commands;

    cmds.register_fn(
        "remote-connect",
        "Connect to a remote workspace URI (ssh://, devcontainer://, or wsl://)",
        vec![ArgSpec::new("uri", ArgType::String)],
        |editor, args| {
            let uri = args
                .get("uri")
                .and_then(|a| a.as_string())
                .ok_or("uri required")?;
            let target = editor.remote.connect_uri(uri)?;
            editor.show_message(
                MessageKind::Info,
                format!("connected to {} ({})", target.label, target.remote_root),
            );
            Ok(())
        },
    );

    cmds.register_fn(
        "remote-disconnect",
        "Disconnect the active (or specified) remote workspace",
        vec![ArgSpec::optional(
            "id",
            ArgType::String,
            ArgValue::String(String::new()),
        )],
        |editor, args| {
            let id = args
                .get("id")
                .and_then(|a| a.as_string())
                .filter(|s| !s.is_empty());
            if editor.remote.disconnect(id) {
                editor.show_message(MessageKind::Info, "remote workspace disconnected");
            }
            Ok(())
        },
    );

    cmds.register_fn(
        "remote-open-file",
        "Read a file from the active remote workspace into a buffer",
        vec![ArgSpec::new("path", ArgType::String)],
        |editor, args| {
            let path = args
                .get("path")
                .and_then(|a| a.as_string())
                .ok_or("path required")?;
            let target = editor
                .remote
                .active()
                .ok_or("no active remote workspace")?
                .clone();
            let text = target.read_file(path)?;
            let name = format!("{}://{path}", target.kind.kind_name());
            let buf_id = editor.create_buffer_from_str(&name, &text);
            if let Some(arc) = editor.buffers.get(buf_id) {
                arc.lock().unwrap_or_else(|e| e.into_inner()).path = Some(path.to_string());
            }
            editor.frame_dirty = true;
            Ok(())
        },
    );

    cmds.register_fn(
        "remote-save-file",
        "Write the current buffer back to the active remote workspace",
        vec![],
        |editor, _| {
            let target = editor
                .remote
                .active()
                .ok_or("no active remote workspace")?
                .clone();
            let buf_id = get_current_buffer_id(editor);
            let (path, text) = {
                let arc = editor.buffers.get(buf_id).ok_or("no active buffer")?;
                let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
                let path = buf.path.clone().ok_or("buffer has no remote path")?;
                (path, buf.slice(0, buf.len()))
            };
            target.write_file(&path, &text)?;
            editor.show_message(MessageKind::Info, format!("saved remote file {path}"));
            Ok(())
        },
    );

    cmds.register_fn(
        "remote-detect-devcontainer",
        "Detect .devcontainer/devcontainer.json in the current project root",
        vec![],
        |editor, _| {
            let root = editor
                .project_manager
                .project
                .root
                .clone()
                .ok_or("no project open")?;
            match editor.remote.detect_devcontainer(&root)? {
                Some(t) => editor.show_message(
                    MessageKind::Info,
                    format!("detected devcontainer: {} ({})", t.label, t.remote_root),
                ),
                None => editor.show_message(
                    MessageKind::Info,
                    "no .devcontainer/devcontainer.json found",
                ),
            }
            Ok(())
        },
    );
}
