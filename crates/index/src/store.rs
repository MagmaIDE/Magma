//! The on-disk index format: schema-versioned JSON lines, one file record
//! per line, written atomically (temp + rename).  A corrupted line is
//! skipped on load — the index rebuilds that file instead of failing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::extract::IndexedSymbol;

pub const SCHEMA_VERSION: u32 = 2;
const HEADER: &str = "MAGMA-INDEX";

/// One indexed file: staleness stamps plus its symbols.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileRecord {
    pub path: String,
    pub mtime_secs: u64,
    pub size: u64,
    /// FNV-1a 64 of the content — the authoritative staleness stamp.
    pub hash: u64,
    pub language: String,
    pub symbols: Vec<IndexedSymbol>,
}

/// Read the repository's current VCS HEAD fingerprint (branch ref + commit)
/// without spawning any subprocesses.  Returns an empty string outside a git
/// repository.
pub fn vcs_head_fingerprint(root: &str) -> String {
    let git_dir = Path::new(root).join(".git");
    let head_path = git_dir.join("HEAD");
    let Ok(head_raw) = std::fs::read_to_string(&head_path) else {
        return String::new();
    };
    let head = head_raw.trim();
    if let Some(ref_rel) = head.strip_prefix("ref:") {
        let ref_rel = ref_rel.trim();
        let ref_path = git_dir.join(ref_rel);
        if let Ok(commit) = std::fs::read_to_string(&ref_path) {
            return format!("{ref_rel}|{}", commit.trim());
        }
        return ref_rel.to_string();
    }
    head.to_string()
}

/// Where the index for a project root lives, under the given state dir.
/// Incorporates the VCS HEAD fingerprint so branch switches get isolated,
/// non-stale indices.
pub fn index_path_for_root(root: &str, state_dir: &Path) -> PathBuf {
    let head = vcs_head_fingerprint(root);
    index_path_for_root_and_head(root, &head, state_dir)
}

pub fn index_path_for_root_and_head(root: &str, head: &str, state_dir: &Path) -> PathBuf {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in root.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    if !head.is_empty() {
        hash ^= b'@' as u64;
        hash = hash.wrapping_mul(0x100000001b3);
        for b in head.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    state_dir
        .join("index")
        .join(format!("{hash:016x}"))
        .join("index.jsonl")
}

/// Load every well-formed record.  A wrong schema version discards
/// everything (the caller re-indexes); a corrupted line only skips itself.
pub fn load(path: &Path) -> HashMap<String, FileRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let mut lines = text.lines();
    let header_ok = lines
        .next()
        .and_then(|l| l.strip_prefix(HEADER))
        .and_then(|rest| rest.trim().strip_prefix("v"))
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v == SCHEMA_VERSION)
        .unwrap_or(false);
    if !header_ok {
        return HashMap::new();
    }
    let mut out = HashMap::new();
    for line in lines {
        match serde_json::from_str::<FileRecord>(line) {
            Ok(rec) => {
                out.insert(rec.path.clone(), rec);
            }
            Err(e) => {
                logging::error!("store.rs:61: {e}");
                continue;
            }
        }
    }
    out
}

/// Persist atomically.  A failed write leaves the previous index intact.
pub fn save(path: &Path, records: &HashMap<String, FileRecord>) -> Result<(), String> {
    let mut text = format!("{HEADER} v{SCHEMA_VERSION}\n");
    let mut recs: Vec<&FileRecord> = records.values().collect();
    recs.sort_by(|a, b| a.path.cmp(&b.path));
    for rec in recs {
        let line = serde_json::to_string(rec).map_err(|e| e.to_string())?;
        text.push_str(&line);
        text.push('\n');
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = PathBuf::from(format!(
        "{}.magma-tmp-{}-{}",
        path.display(),
        std::process::id(),
        seq
    ));
    if let Err(e) = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

/// FNV-1a 64 content hash — the file stamp.
pub fn content_hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
