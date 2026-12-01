//! Typed PluginHost capability broker decoupling plugins from `&mut Editor`.
//!
//! Every plugin-visible operation is expressed as a serializable-ready
//! [`HostRequest`] whose required [`Capability`] is checked in one place before
//! mutating kernel state.  In-process Janet scripts and future out-of-process
//! plugin workers share the same protocol.

use crate::extension::Capability;
use crate::render::damage::DirtyMask;
use crate::state::tool_windows::{PanelContent, ToolWindowSide};
use crate::state::{Editor, MessageKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginCaller {
    Core,
    Plugin(String),
    Revoked(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostRequest {
    ReadOption {
        key: String,
    },
    SetOption {
        key: String,
        value: String,
    },
    ReadBufferText {
        buf_key: usize,
    },
    BufferRevision {
        buf_key: usize,
    },
    RegisterToolWindow {
        id: String,
        title: String,
        side: ToolWindowSide,
        icon: String,
    },
    UpdateToolWindow {
        id: String,
        content: PanelContent,
    },
    ShowStatus {
        message: String,
    },
}

impl HostRequest {
    pub fn required_capability(&self) -> Option<Capability> {
        match self {
            Self::ReadOption { .. } => None,
            Self::SetOption { .. }
            | Self::ReadBufferText { .. }
            | Self::BufferRevision { .. }
            | Self::RegisterToolWindow { .. }
            | Self::UpdateToolWindow { .. }
            | Self::ShowStatus { .. } => Some(Capability::EditorAccess),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostResponse {
    Ok,
    OptionValue(Option<String>),
    Text(String),
    Revision(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    CapabilityDenied {
        plugin: String,
        required: Capability,
    },
    Revoked(String),
    NotFound(String),
}

impl std::fmt::Display for HostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CapabilityDenied { plugin, required } => {
                write!(
                    f,
                    "plugin '{plugin}' lacks capability '{}'",
                    required.as_str()
                )
            }
            Self::Revoked(plugin) => write!(f, "plugin '{plugin}' has been revoked"),
            Self::NotFound(what) => write!(f, "not found: {what}"),
        }
    }
}

impl std::error::Error for HostError {}

/// Narrow broker interface between plugins and the editor kernel.
pub trait PluginHost {
    fn execute(
        &mut self,
        caller: &PluginCaller,
        req: HostRequest,
    ) -> Result<HostResponse, HostError>;
}

impl PluginHost for Editor {
    fn execute(
        &mut self,
        caller: &PluginCaller,
        req: HostRequest,
    ) -> Result<HostResponse, HostError> {
        match caller {
            PluginCaller::Core => {}
            PluginCaller::Revoked(name) => return Err(HostError::Revoked(name.clone())),
            PluginCaller::Plugin(name) => {
                if let Some(cap) = req.required_capability()
                    && !self.extension_registry.has_capability(name, &cap)
                {
                    return Err(HostError::CapabilityDenied {
                        plugin: name.clone(),
                        required: cap,
                    });
                }
            }
        }

        let owner = match caller {
            PluginCaller::Plugin(name) => Some(name.clone()),
            _ => None,
        };

        match req {
            HostRequest::ReadOption { key } => {
                Ok(HostResponse::OptionValue(self.options.get(&key).cloned()))
            }
            HostRequest::SetOption { key, value } => {
                self.options.insert(key, value);
                self.invalidation.mark(DirtyMask::ALL);
                self.frame_dirty = true;
                Ok(HostResponse::Ok)
            }
            HostRequest::ReadBufferText { buf_key } => {
                let buf = self
                    .buffers
                    .get(buf_key)
                    .ok_or_else(|| HostError::NotFound(format!("buffer {buf_key}")))?;
                let guard = buf.lock().unwrap_or_else(|e| e.into_inner());
                let text = guard.slice(0, guard.len());
                Ok(HostResponse::Text(text))
            }
            HostRequest::BufferRevision { buf_key } => {
                let buf = self
                    .buffers
                    .get(buf_key)
                    .ok_or_else(|| HostError::NotFound(format!("buffer {buf_key}")))?;
                let rev = buf.lock().unwrap_or_else(|e| e.into_inner()).revision();
                Ok(HostResponse::Revision(rev))
            }
            HostRequest::RegisterToolWindow {
                id,
                title,
                side,
                icon,
            } => {
                self.tool_windows.register(id, title, side, icon, owner);
                self.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                self.frame_dirty = true;
                Ok(HostResponse::Ok)
            }
            HostRequest::UpdateToolWindow { id, content } => {
                if !self.tool_windows.set_content(&id, content) {
                    return Err(HostError::NotFound(format!("tool window '{id}'")));
                }
                self.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                self.frame_dirty = true;
                Ok(HostResponse::Ok)
            }
            HostRequest::ShowStatus { message } => {
                self.show_message(MessageKind::Info, message);
                self.invalidation.mark(DirtyMask::CHROME_STATUS);
                self.frame_dirty = true;
                Ok(HostResponse::Ok)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension::ExtensionManifest;
    use crate::storage::DiskFileSystem;

    #[test]
    fn plugin_host_enforces_capabilities_and_revocation_centrally() {
        let mut ed = Editor::new(Box::new(DiskFileSystem));
        let buf_key = ed.create_buffer_from_str("main.rs", "fn main() {}");

        ed.extension_registry.register(ExtensionManifest::new(
            "readonly-plugin",
            "0.1.0",
            vec![],
            "init.janet",
        ));
        ed.extension_registry.register(ExtensionManifest::new(
            "editor-plugin",
            "0.1.0",
            vec![Capability::EditorAccess],
            "init.janet",
        ));

        let denied = ed.execute(
            &PluginCaller::Plugin("readonly-plugin".into()),
            HostRequest::ReadBufferText { buf_key },
        );
        assert_eq!(
            denied,
            Err(HostError::CapabilityDenied {
                plugin: "readonly-plugin".into(),
                required: Capability::EditorAccess,
            })
        );

        let allowed = ed.execute(
            &PluginCaller::Plugin("editor-plugin".into()),
            HostRequest::ReadBufferText { buf_key },
        );
        assert_eq!(allowed, Ok(HostResponse::Text("fn main() {}".into())));

        let revoked = ed.execute(
            &PluginCaller::Revoked("editor-plugin".into()),
            HostRequest::ReadOption {
                key: "tab-width".into(),
            },
        );
        assert_eq!(revoked, Err(HostError::Revoked("editor-plugin".into())));
    }

    #[test]
    fn plugin_host_updates_tool_window_and_marks_only_tool_window_dirty() {
        let mut ed = Editor::new(Box::new(DiskFileSystem));
        let _ = ed.invalidation.take();

        assert_eq!(
            ed.execute(
                &PluginCaller::Core,
                HostRequest::RegisterToolWindow {
                    id: "usages".into(),
                    title: "Find Usages".into(),
                    side: ToolWindowSide::Bottom,
                    icon: "search".into(),
                },
            ),
            Ok(HostResponse::Ok)
        );
        assert!(ed.invalidation.mask.contains(DirtyMask::TOOL_WINDOWS));
        assert!(!ed.invalidation.needs_surface_repaint());
    }
}
