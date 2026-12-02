//! Lightweight Virtual File System with dense `FileId` interning.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FileId(pub u32);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMeta {
    pub mtime_secs: u64,
    pub size: u64,
    pub content_hash: u64,
    pub language: String,
    pub is_open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VfsChange {
    Added(FileId),
    Modified(FileId),
    Removed(FileId),
    Renamed {
        id: FileId,
        old_path: String,
        new_path: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Vfs {
    path_to_id: HashMap<String, FileId>,
    id_to_path: Vec<Option<String>>,
    meta: HashMap<FileId, FileMeta>,
    free_ids: Vec<u32>,
}

impl Vfs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn intern(&mut self, path: &str) -> (FileId, bool) {
        if let Some(&id) = self.path_to_id.get(path) {
            return (id, false);
        }
        let raw = if let Some(reused) = self.free_ids.pop() {
            self.id_to_path[reused as usize] = Some(path.to_string());
            reused
        } else {
            let idx = self.id_to_path.len() as u32;
            self.id_to_path.push(Some(path.to_string()));
            idx
        };
        let id = FileId(raw);
        self.path_to_id.insert(path.to_string(), id);
        (id, true)
    }

    pub fn id_of(&self, path: &str) -> Option<FileId> {
        self.path_to_id.get(path).copied()
    }

    pub fn path_of(&self, id: FileId) -> Option<&str> {
        self.id_to_path.get(id.0 as usize)?.as_deref()
    }

    pub fn set_meta(&mut self, id: FileId, meta: FileMeta) {
        if self.path_of(id).is_some() {
            self.meta.insert(id, meta);
        }
    }

    pub fn meta(&self, id: FileId) -> Option<&FileMeta> {
        self.meta.get(&id)
    }

    pub fn remove_path(&mut self, path: &str) -> Option<VfsChange> {
        let id = self.path_to_id.remove(path)?;
        if let Some(slot) = self.id_to_path.get_mut(id.0 as usize) {
            *slot = None;
        }
        self.meta.remove(&id);
        self.free_ids.push(id.0);
        Some(VfsChange::Removed(id))
    }

    pub fn rename_path(&mut self, old_path: &str, new_path: &str) -> Option<VfsChange> {
        let id = self.path_to_id.remove(old_path)?;
        if let Some(existing) = self.path_to_id.remove(new_path) {
            if let Some(slot) = self.id_to_path.get_mut(existing.0 as usize) {
                *slot = None;
            }
            self.meta.remove(&existing);
            self.free_ids.push(existing.0);
        }
        self.path_to_id.insert(new_path.to_string(), id);
        if let Some(slot) = self.id_to_path.get_mut(id.0 as usize) {
            *slot = Some(new_path.to_string());
        }
        Some(VfsChange::Renamed {
            id,
            old_path: old_path.to_string(),
            new_path: new_path.to_string(),
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = (FileId, &str)> {
        self.id_to_path
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.as_deref().map(|s| (FileId(i as u32), s)))
    }

    pub fn len(&self) -> usize {
        self.path_to_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.path_to_id.is_empty()
    }

    pub fn clear(&mut self) {
        self.path_to_id.clear();
        self.id_to_path.clear();
        self.meta.clear();
        self.free_ids.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intern_lookup_remove_and_reuse() {
        let mut vfs = Vfs::new();
        let (a, added_a) = vfs.intern("src/lib.rs");
        assert!(added_a);
        let (a2, added_a2) = vfs.intern("src/lib.rs");
        assert!(!added_a2);
        assert_eq!(a, a2);
        assert_eq!(vfs.path_of(a), Some("src/lib.rs"));
        assert_eq!(vfs.id_of("src/lib.rs"), Some(a));

        let (b, _) = vfs.intern("src/main.rs");
        assert_ne!(a, b);
        assert_eq!(vfs.len(), 2);

        let change = vfs.remove_path("src/lib.rs");
        assert_eq!(change, Some(VfsChange::Removed(a)));
        assert_eq!(vfs.path_of(a), None);
        assert_eq!(vfs.len(), 1);

        let (c, added_c) = vfs.intern("src/util.rs");
        assert!(added_c);
        assert_eq!(c, a);
        assert_eq!(vfs.path_of(c), Some("src/util.rs"));
    }

    #[test]
    fn rename_preserves_file_id_and_metadata() {
        let mut vfs = Vfs::new();
        let (id, _) = vfs.intern("src/old.rs");
        vfs.set_meta(
            id,
            FileMeta {
                mtime_secs: 42,
                size: 100,
                content_hash: 99,
                language: "rust".into(),
                is_open: true,
            },
        );
        let change = vfs.rename_path("src/old.rs", "src/new.rs");
        assert_eq!(
            change,
            Some(VfsChange::Renamed {
                id,
                old_path: "src/old.rs".into(),
                new_path: "src/new.rs".into(),
            })
        );
        assert_eq!(vfs.id_of("src/old.rs"), None);
        assert_eq!(vfs.id_of("src/new.rs"), Some(id));
        assert_eq!(vfs.meta(id).map(|m| m.size), Some(100));
    }
}
