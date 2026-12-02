//! Typed PluginHost capability broker decoupling plugins from `&mut Editor`.
//!
//! Every plugin-visible operation is expressed as a serializable-ready
//! [`HostRequest`] whose required [`Capability`] is checked in one place before
//! mutating kernel state.  In-process Janet scripts and future out-of-process
//! plugin workers share the same protocol.

use serde::{Deserialize, Serialize};

use crate::extension::Capability;
use crate::render::damage::DirtyMask;
use crate::state::tool_windows::{PanelContent, ToolWindowAction, ToolWindowSide};
use crate::state::{Editor, MessageKind};

const MAX_IPC_BUFFER_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginCaller {
    Core,
    Plugin(String),
    Revoked(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferSummary {
    pub buf_key: usize,
    pub buffer_id: u64,
    pub name: String,
    pub path: Option<String>,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolWindowSummary {
    pub id: String,
    pub title: String,
    pub side: ToolWindowSide,
    pub icon: String,
    pub visible: bool,
    pub owner: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum HostRequest {
    ReadOption {
        key: String,
    },
    SetOption {
        key: String,
        value: String,
    },
    ListBuffers,
    ReadBufferText {
        buf_key: usize,
    },
    ReadBufferById {
        buffer_id: u64,
    },
    BufferRevision {
        buf_key: usize,
    },
    BufferRevisionById {
        buffer_id: u64,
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
    SetToolWindowActions {
        id: String,
        actions: Vec<ToolWindowAction>,
    },
    SetToolWindowDock {
        id: String,
        side: ToolWindowSide,
    },
    UnregisterToolWindow {
        id: String,
    },
    ListToolWindows,
    GetPluginState {
        key: String,
    },
    SetPluginState {
        key: String,
        value: String,
    },
    DelPluginState {
        key: String,
    },
    ShowStatus {
        message: String,
    },
}

impl HostRequest {
    pub fn required_capability(&self) -> Option<Capability> {
        match self {
            Self::ReadOption { .. } | Self::ListToolWindows | Self::GetPluginState { .. } => None,
            Self::ListBuffers
            | Self::ReadBufferText { .. }
            | Self::ReadBufferById { .. }
            | Self::BufferRevision { .. }
            | Self::BufferRevisionById { .. } => Some(Capability::EditorRead),
            Self::SetOption { .. }
            | Self::RegisterToolWindow { .. }
            | Self::UpdateToolWindow { .. }
            | Self::SetToolWindowActions { .. }
            | Self::SetToolWindowDock { .. }
            | Self::UnregisterToolWindow { .. }
            | Self::SetPluginState { .. }
            | Self::DelPluginState { .. }
            | Self::ShowStatus { .. } => Some(Capability::EditorAccess),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "kebab-case")]
pub enum HostResponse {
    Ok,
    Bool(bool),
    OptionValue(Option<String>),
    Text(String),
    Revision(u64),
    Buffers(Vec<BufferSummary>),
    ToolWindows(Vec<ToolWindowSummary>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "error", content = "detail", rename_all = "kebab-case")]
pub enum HostError {
    CapabilityDenied {
        plugin: String,
        #[serde(with = "capability_serde")]
        required: Capability,
    },
    OwnershipDenied {
        plugin: String,
        resource: String,
    },
    Revoked(String),
    NotFound(String),
    InvalidRequest(String),
}

pub(crate) mod capability_serde {
    use crate::extension::Capability;
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(cap: &Capability, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(cap.as_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Capability, D::Error> {
        let s = String::deserialize(d)?;
        Capability::from_str(&s)
            .ok_or_else(|| de::Error::custom(format!("unknown capability '{s}'")))
    }

    pub fn serialize_vec<S: Serializer>(caps: &[Capability], s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = s.serialize_seq(Some(caps.len()))?;
        for c in caps {
            seq.serialize_element(c.as_str())?;
        }
        seq.end()
    }

    pub fn deserialize_vec<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Capability>, D::Error> {
        let raw = Vec::<String>::deserialize(d)?;
        raw.into_iter()
            .map(|s| {
                Capability::from_str(&s)
                    .ok_or_else(|| de::Error::custom(format!("unknown capability '{s}'")))
            })
            .collect()
    }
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
            Self::OwnershipDenied { plugin, resource } => {
                write!(f, "plugin '{plugin}' does not own {resource}")
            }
            Self::Revoked(plugin) => write!(f, "plugin '{plugin}' has been revoked"),
            Self::NotFound(what) => write!(f, "not found: {what}"),
            Self::InvalidRequest(msg) => write!(f, "invalid request: {msg}"),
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

fn scoped_state_key(owner: Option<&str>, key: &str) -> String {
    match owner {
        Some(plugin) => format!("plugin:{plugin}:{key}"),
        None => key.to_string(),
    }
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
                if self.extension_registry.is_revoked(name) {
                    return Err(HostError::Revoked(name.clone()));
                }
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
        let check_panel_owner = |ed: &Editor, id: &str| -> Result<(), HostError> {
            if ed.tool_windows.can_mutate(id, owner.as_deref()) {
                Ok(())
            } else {
                Err(HostError::OwnershipDenied {
                    plugin: owner.clone().unwrap_or_default(),
                    resource: format!("tool window '{id}'"),
                })
            }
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
            HostRequest::ListBuffers => {
                let mut list: Vec<BufferSummary> = self
                    .buffers
                    .iter()
                    .map(|(buf_key, arc)| {
                        let g = arc.lock().unwrap_or_else(|e| e.into_inner());
                        BufferSummary {
                            buf_key,
                            buffer_id: g.id.0,
                            name: g.name.clone(),
                            path: g.path.clone(),
                            revision: g.revision(),
                        }
                    })
                    .collect();
                list.sort_by_key(|b| b.buffer_id);
                Ok(HostResponse::Buffers(list))
            }
            HostRequest::ReadBufferText { buf_key } => {
                let buf = self
                    .buffers
                    .get(buf_key)
                    .ok_or_else(|| HostError::NotFound(format!("buffer {buf_key}")))?;
                let guard = buf.lock().unwrap_or_else(|e| e.into_inner());
                let len = guard.len();
                if len > MAX_IPC_BUFFER_BYTES {
                    return Err(HostError::InvalidRequest(format!(
                        "buffer {buf_key} exceeds {MAX_IPC_BUFFER_BYTES}-byte IPC limit"
                    )));
                }
                Ok(HostResponse::Text(guard.slice(0, len)))
            }
            HostRequest::ReadBufferById { buffer_id } => {
                let buf = self
                    .buffers
                    .iter()
                    .find_map(|(_, arc)| {
                        let g = arc.lock().unwrap_or_else(|e| e.into_inner());
                        (g.id.0 == buffer_id).then(|| arc.clone())
                    })
                    .ok_or_else(|| HostError::NotFound(format!("buffer id {buffer_id}")))?;
                let guard = buf.lock().unwrap_or_else(|e| e.into_inner());
                let len = guard.len();
                if len > MAX_IPC_BUFFER_BYTES {
                    return Err(HostError::InvalidRequest(format!(
                        "buffer id {buffer_id} exceeds {MAX_IPC_BUFFER_BYTES}-byte IPC limit"
                    )));
                }
                Ok(HostResponse::Text(guard.slice(0, len)))
            }
            HostRequest::BufferRevision { buf_key } => {
                let buf = self
                    .buffers
                    .get(buf_key)
                    .ok_or_else(|| HostError::NotFound(format!("buffer {buf_key}")))?;
                let rev = buf.lock().unwrap_or_else(|e| e.into_inner()).revision();
                Ok(HostResponse::Revision(rev))
            }
            HostRequest::BufferRevisionById { buffer_id } => {
                let rev = self
                    .buffers
                    .iter()
                    .find_map(|(_, arc)| {
                        let g = arc.lock().unwrap_or_else(|e| e.into_inner());
                        (g.id.0 == buffer_id).then(|| g.revision())
                    })
                    .ok_or_else(|| HostError::NotFound(format!("buffer id {buffer_id}")))?;
                Ok(HostResponse::Revision(rev))
            }
            HostRequest::RegisterToolWindow {
                id,
                title,
                side,
                icon,
            } => {
                check_panel_owner(self, &id)?;
                self.tool_windows.register(id, title, side, icon, owner);
                self.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                self.frame_dirty = true;
                Ok(HostResponse::Ok)
            }
            HostRequest::UpdateToolWindow { id, content } => {
                check_panel_owner(self, &id)?;
                if !self.tool_windows.set_content(&id, content) {
                    return Err(HostError::NotFound(format!("tool window '{id}'")));
                }
                self.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                self.frame_dirty = true;
                Ok(HostResponse::Ok)
            }
            HostRequest::SetToolWindowActions { id, actions } => {
                check_panel_owner(self, &id)?;
                if !self.tool_windows.set_actions(&id, actions) {
                    return Err(HostError::NotFound(format!("tool window '{id}'")));
                }
                self.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                self.frame_dirty = true;
                Ok(HostResponse::Ok)
            }
            HostRequest::SetToolWindowDock { id, side } => {
                check_panel_owner(self, &id)?;
                if !self.tool_windows.set_dock(&id, side) {
                    return Err(HostError::NotFound(format!("tool window '{id}'")));
                }
                self.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                self.frame_dirty = true;
                Ok(HostResponse::Ok)
            }
            HostRequest::UnregisterToolWindow { id } => {
                check_panel_owner(self, &id)?;
                let removed = self.tool_windows.unregister(&id);
                if removed {
                    self.invalidation.mark(DirtyMask::TOOL_WINDOWS);
                    self.frame_dirty = true;
                }
                Ok(HostResponse::Bool(removed))
            }
            HostRequest::ListToolWindows => {
                let list = self
                    .tool_windows
                    .list()
                    .into_iter()
                    .map(|p| ToolWindowSummary {
                        id: p.id.clone(),
                        title: p.title.clone(),
                        side: p.side,
                        icon: p.icon.clone(),
                        visible: p.visible,
                        owner: p.owner.clone(),
                    })
                    .collect();
                Ok(HostResponse::ToolWindows(list))
            }
            HostRequest::GetPluginState { key } => {
                let k = scoped_state_key(owner.as_deref(), &key);
                Ok(HostResponse::OptionValue(
                    self.plugin_state.get(&k).cloned(),
                ))
            }
            HostRequest::SetPluginState { key, value } => {
                let k = scoped_state_key(owner.as_deref(), &key);
                self.plugin_state.insert(k, value);
                Ok(HostResponse::Ok)
            }
            HostRequest::DelPluginState { key } => {
                let k = scoped_state_key(owner.as_deref(), &key);
                Ok(HostResponse::Bool(self.plugin_state.remove(&k).is_some()))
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
                required: Capability::EditorRead,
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
