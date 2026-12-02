//! Background-event handler for out-of-process plugin IPC workers.

use crate::plugin_host::{PluginCaller, PluginHost};
use crate::plugin_ipc::PluginIpcEvent;
use crate::render::damage::DirtyMask;
use crate::state::{Editor, MessageKind};

use super::super::BackgroundEvent;

pub(super) fn handle(ed: &mut Editor, event: BackgroundEvent) {
    let BackgroundEvent::PluginIpc(ev) = event else {
        return;
    };
    match ev {
        PluginIpcEvent::HostCall {
            plugin,
            id,
            request,
        } => {
            let caller = PluginCaller::Plugin(plugin.clone());
            let result = ed.execute(&caller, request);
            let _ = ed.plugin_ipc_mut().send_reply(&plugin, id, result);
        }
        PluginIpcEvent::CommandResult {
            plugin,
            ok,
            message,
            ..
        } => {
            if !ok {
                let msg = message.unwrap_or_else(|| "command failed".to_string());
                ed.show_message(MessageKind::Error, format!("plugin '{plugin}': {msg}"));
                ed.invalidation.mark(DirtyMask::CHROME_STATUS);
                ed.frame_dirty = true;
            }
        }
        PluginIpcEvent::ProtocolError { plugin, message } => {
            ed.show_message(
                MessageKind::Error,
                format!("plugin '{plugin}' IPC error: {message}"),
            );
            ed.invalidation.mark(DirtyMask::CHROME_STATUS);
            ed.frame_dirty = true;
        }
        PluginIpcEvent::Exited { plugin, exit_code } => {
            ed.plugin_ipc_mut().mark_exited(&plugin);
            if let Some(rec) = ed.plugin_registry.get_mut(&plugin) {
                rec.loaded = false;
            }
            let removed = ed.tool_windows.unregister_by_owner(&plugin);
            if removed > 0 {
                ed.invalidation.mark(DirtyMask::TOOL_WINDOWS);
            }
            if let Some(code) = exit_code
                && code != 0
            {
                ed.show_message(
                    MessageKind::Error,
                    format!("plugin '{plugin}' exited with code {code}"),
                );
                ed.invalidation.mark(DirtyMask::CHROME_STATUS);
            }
            ed.frame_dirty = true;
        }
    }
}
