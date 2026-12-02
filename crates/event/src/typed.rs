//! Typed core event enum with lossless conversion to/from `EventData` so
//! Rust producers and subscribers get compile-time field checking while
//! remaining wire-compatible with Janet event handlers.

use std::collections::HashMap;

use crate::{EventBus, EventData, keys::events as keys};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreEvent {
    BufferChanged {
        buffer_id: usize,
        revision_before: u64,
        revision_after: u64,
        edits: Vec<(usize, usize, usize)>,
    },
    BufferCreated {
        buffer_id: usize,
        name: String,
        path: String,
    },
    BufferClosed {
        buffer_id: usize,
    },
    BufferFocused {
        buffer_id: usize,
    },
    BufferAfterSave {
        buffer_id: usize,
        path: String,
    },
    CursorMoved {
        buffer_id: usize,
        cursor: usize,
    },
    ModeChanged {
        from: String,
        to: String,
    },
    TsTreeUpdated {
        buffer_id: usize,
    },
}

fn format_spans(edits: &[(usize, usize, usize)]) -> String {
    edits
        .iter()
        .map(|(s, oe, ne)| format!("{s}:{oe}:{ne}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_spans(raw: &str) -> Vec<(usize, usize, usize)> {
    if raw.is_empty() {
        return Vec::new();
    }
    raw.split(',')
        .filter_map(|part| {
            let mut it = part.split(':');
            let s = it.next()?.parse().ok()?;
            let oe = it.next()?.parse().ok()?;
            let ne = it.next()?.parse().ok()?;
            Some((s, oe, ne))
        })
        .collect()
}

impl CoreEvent {
    pub fn name(&self) -> &'static str {
        match self {
            Self::BufferChanged { .. } => keys::BUFFER_CHANGED,
            Self::BufferCreated { .. } => keys::BUFFER_CREATED,
            Self::BufferClosed { .. } => keys::BUFFER_CLOSED,
            Self::BufferFocused { .. } => keys::BUFFER_FOCUSED,
            Self::BufferAfterSave { .. } => keys::BUFFER_AFTER_SAVE,
            Self::CursorMoved { .. } => keys::CURSOR_MOVED,
            Self::ModeChanged { .. } => keys::MODE_CHANGED,
            Self::TsTreeUpdated { .. } => "ts-tree-updated",
        }
    }

    pub fn to_data(&self) -> EventData {
        let mut m = HashMap::new();
        match self {
            Self::BufferChanged {
                buffer_id,
                revision_before,
                revision_after,
                edits,
            } => {
                m.insert("buffer-id".into(), buffer_id.to_string());
                m.insert("revision-before".into(), revision_before.to_string());
                m.insert("revision-after".into(), revision_after.to_string());
                m.insert("edits".into(), format_spans(edits));
            }
            Self::BufferCreated {
                buffer_id,
                name,
                path,
            } => {
                m.insert("buffer-id".into(), buffer_id.to_string());
                m.insert("name".into(), name.clone());
                m.insert("path".into(), path.clone());
            }
            Self::BufferClosed { buffer_id }
            | Self::BufferFocused { buffer_id }
            | Self::TsTreeUpdated { buffer_id } => {
                m.insert("buffer-id".into(), buffer_id.to_string());
            }
            Self::BufferAfterSave { buffer_id, path } => {
                m.insert("buffer-id".into(), buffer_id.to_string());
                m.insert("path".into(), path.clone());
            }
            Self::CursorMoved { buffer_id, cursor } => {
                m.insert("buffer-id".into(), buffer_id.to_string());
                m.insert("cursor".into(), cursor.to_string());
            }
            Self::ModeChanged { from, to } => {
                m.insert("from".into(), from.clone());
                m.insert("to".into(), to.clone());
            }
        }
        m
    }

    pub fn decode(name: &str, data: &EventData) -> Option<Self> {
        match name {
            keys::BUFFER_CHANGED => Some(Self::BufferChanged {
                buffer_id: data.get("buffer-id")?.parse().ok()?,
                revision_before: data.get("revision-before")?.parse().ok()?,
                revision_after: data.get("revision-after")?.parse().ok()?,
                edits: parse_spans(data.get("edits").map(String::as_str).unwrap_or("")),
            }),
            keys::BUFFER_CREATED => Some(Self::BufferCreated {
                buffer_id: data.get("buffer-id")?.parse().ok()?,
                name: data.get("name")?.clone(),
                path: data.get("path").cloned().unwrap_or_default(),
            }),
            keys::BUFFER_CLOSED => Some(Self::BufferClosed {
                buffer_id: data.get("buffer-id")?.parse().ok()?,
            }),
            keys::BUFFER_FOCUSED => Some(Self::BufferFocused {
                buffer_id: data.get("buffer-id")?.parse().ok()?,
            }),
            keys::BUFFER_AFTER_SAVE => Some(Self::BufferAfterSave {
                buffer_id: data.get("buffer-id")?.parse().ok()?,
                path: data.get("path")?.clone(),
            }),
            keys::CURSOR_MOVED => Some(Self::CursorMoved {
                buffer_id: data.get("buffer-id")?.parse().ok()?,
                cursor: data.get("cursor")?.parse().ok()?,
            }),
            keys::MODE_CHANGED => Some(Self::ModeChanged {
                from: data.get("from")?.clone(),
                to: data.get("to")?.clone(),
            }),
            "ts-tree-updated" => Some(Self::TsTreeUpdated {
                buffer_id: data.get("buffer-id")?.parse().ok()?,
            }),
            _ => None,
        }
    }
}

impl EventBus {
    pub fn emit_core(&mut self, event: &CoreEvent) {
        self.emit(event.name(), event.to_data());
    }

    pub fn on_core<F>(&mut self, event_name: &'static str, handler: F) -> u64
    where
        F: Fn(CoreEvent) + Send + Sync + 'static,
    {
        self.on(event_name, move |data| {
            if let Some(ev) = CoreEvent::decode(event_name, data) {
                handler(ev);
            }
            None
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn core_events_roundtrip_and_dispatch_typed() {
        let mut bus = EventBus::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_c = seen.clone();
        bus.on_core(keys::BUFFER_CHANGED, move |ev| {
            seen_c.lock().unwrap().push(ev);
        });

        let ev = CoreEvent::BufferChanged {
            buffer_id: 7,
            revision_before: 10,
            revision_after: 11,
            edits: vec![(0, 0, 3), (12, 15, 14)],
        };
        bus.emit_core(&ev);
        bus.drain_and_dispatch();

        let captured = seen.lock().unwrap();
        assert_eq!(captured.as_slice(), &[ev]);
    }
}
