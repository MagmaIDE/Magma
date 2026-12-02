//! Generic `FileIndexer` trait and O(file) incremental `InvertedIndex`.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use project::FileId;

pub trait FileIndexer: Send + Sync {
    type Key: Eq + Hash + Clone + Send + Sync;
    type Value: Clone + Send + Sync;

    fn id(&self) -> &'static str;
    fn version(&self) -> u32;
    fn index_file(&self, path: &str, text: &str) -> Vec<(Self::Key, Self::Value)>;
}

#[derive(Debug, Clone)]
pub struct InvertedIndex<K: Eq + Hash, V> {
    by_file: HashMap<FileId, Vec<K>>,
    by_key: HashMap<K, Vec<(FileId, V)>>,
    hashes: HashMap<FileId, u64>,
}

impl<K: Eq + Hash, V> Default for InvertedIndex<K, V> {
    fn default() -> Self {
        Self {
            by_file: HashMap::new(),
            by_key: HashMap::new(),
            hashes: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash + Clone, V: Clone> InvertedIndex<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Update entries for `file_id` if `content_hash` changed.
    /// Returns true if the index was updated, false if skipped as current.
    pub fn update_file(&mut self, file_id: FileId, content_hash: u64, entries: Vec<(K, V)>) -> bool {
        if self.hashes.get(&file_id) == Some(&content_hash) {
            return false;
        }
        self.remove_file(file_id);
        let mut keys = Vec::with_capacity(entries.len());
        let mut seen = HashSet::with_capacity(entries.len());
        for (k, v) in entries {
            if seen.insert(k.clone()) {
                keys.push(k.clone());
            }
            self.by_key.entry(k).or_default().push((file_id, v));
        }
        self.by_file.insert(file_id, keys);
        self.hashes.insert(file_id, content_hash);
        true
    }

    pub fn remove_file(&mut self, file_id: FileId) {
        self.hashes.remove(&file_id);
        let Some(old_keys) = self.by_file.remove(&file_id) else {
            return;
        };
        for key in old_keys {
            if let Some(bucket) = self.by_key.get_mut(&key) {
                bucket.retain(|(fid, _)| *fid != file_id);
                if bucket.is_empty() {
                    self.by_key.remove(&key);
                }
            }
        }
    }

    pub fn get(&self, key: &K) -> &[(FileId, V)] {
        self.by_key.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn query_scoped(&self, key: &K, allowed: &HashSet<FileId>) -> Vec<(FileId, V)> {
        self.get(key)
            .iter()
            .filter(|(fid, _)| allowed.contains(fid))
            .cloned()
            .collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &[(FileId, V)])> {
        self.by_key.iter().map(|(k, v)| (k, v.as_slice()))
    }

    pub fn file_count(&self) -> usize {
        self.hashes.len()
    }

    pub fn key_count(&self) -> usize {
        self.by_key.len()
    }

    pub fn clear(&mut self) {
        self.by_file.clear();
        self.by_key.clear();
        self.hashes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_update_skips_same_hash_and_removes_stale_keys() {
        let mut idx: InvertedIndex<String, usize> = InvertedIndex::new();
        let f1 = FileId(1);
        let f2 = FileId(2);

        assert!(idx.update_file(f1, 100, vec![("alpha".into(), 1), ("beta".into(), 2)]));
        assert!(!idx.update_file(f1, 100, vec![("gamma".into(), 3)]));
        assert!(idx.update_file(f2, 200, vec![("alpha".into(), 10)]));
        assert_eq!(idx.get(&"alpha".to_string()).len(), 2);

        assert!(idx.update_file(f1, 101, vec![("gamma".into(), 5)]));
        assert_eq!(idx.get(&"alpha".to_string()), &[(f2, 10)]);
        assert!(idx.get(&"beta".to_string()).is_empty());
        assert_eq!(idx.get(&"gamma".to_string()), &[(f1, 5)]);

        idx.remove_file(f2);
        assert!(idx.get(&"alpha".to_string()).is_empty());
        assert_eq!(idx.file_count(), 1);
    }
}
