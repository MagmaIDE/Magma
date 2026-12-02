//! Built-in `FileIndexer` implementations: stub symbols, import edges,
//! trigrams for fast candidate pre-filtering, and TODO markers.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::extract::extract;
use crate::file_index::FileIndexer;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StubEntry {
    pub name: String,
    pub kind: String,
    pub line: usize,
    pub byte_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportEdge {
    pub target: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoEntry {
    pub tag: String,
    pub line: usize,
    pub text: String,
}

pub struct StubSymbolIndexer;

impl FileIndexer for StubSymbolIndexer {
    type Key = String;
    type Value = StubEntry;

    fn id(&self) -> &'static str {
        "stub-symbols"
    }

    fn version(&self) -> u32 {
        1
    }

    fn index_file(&self, path: &str, text: &str) -> Vec<(String, StubEntry)> {
        let mut line_starts = vec![0usize];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        extract(path, text)
            .into_iter()
            .map(|sym| {
                let byte_offset = line_starts.get(sym.line).copied().unwrap_or(0);
                let key = sym.name.clone();
                (
                    key,
                    StubEntry {
                        name: sym.name,
                        kind: sym.kind,
                        line: sym.line,
                        byte_offset,
                    },
                )
            })
            .collect()
    }
}

pub struct ImportEdgeIndexer;

impl FileIndexer for ImportEdgeIndexer {
    type Key = String;
    type Value = ImportEdge;

    fn id(&self) -> &'static str {
        "import-edges"
    }

    fn version(&self) -> u32 {
        1
    }

    fn index_file(&self, _path: &str, text: &str) -> Vec<(String, ImportEdge)> {
        let mut out = Vec::new();
        for (line_idx, raw) in text.lines().enumerate() {
            let line = raw.trim();
            let target = if let Some(rest) = line.strip_prefix("use ") {
                rest.trim_end_matches(';').trim().to_string()
            } else if let Some(rest) = line.strip_prefix("mod ") {
                rest.trim_end_matches(';').trim().to_string()
            } else if let Some(rest) = line.strip_prefix("from ") {
                rest.split_whitespace().next().unwrap_or("").to_string()
            } else if let Some(rest) = line.strip_prefix("import ") {
                extract_quoted(rest)
                    .unwrap_or_else(|| rest.split_whitespace().next().unwrap_or("").to_string())
            } else if let Some(rest) = line.strip_prefix("#include ") {
                rest.trim()
                    .trim_matches(|c| c == '"' || c == '<' || c == '>')
                    .to_string()
            } else if let Some(rest) = line.strip_prefix("(import ") {
                rest.trim_end_matches(')')
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_string()
            } else {
                continue;
            };
            if !target.is_empty() {
                out.push((
                    target.clone(),
                    ImportEdge {
                        target,
                        line: line_idx,
                    },
                ));
            }
        }
        out
    }
}

fn extract_quoted(s: &str) -> Option<String> {
    for quote in ['"', '\''] {
        if let Some(start) = s.find(quote) {
            let tail = &s[start + 1..];
            if let Some(end) = tail.find(quote) {
                return Some(tail[..end].to_string());
            }
        }
    }
    None
}

/// Cap unique trigrams per file so minified/generated bundles cannot blow up memory.
const MAX_TRIGRAMS_PER_FILE: usize = 8192;

pub struct TrigramIndexer;

impl TrigramIndexer {
    pub fn trigrams_of(text: &str) -> Vec<[u8; 3]> {
        let lower: Vec<u8> = text.bytes().map(|b| b.to_ascii_lowercase()).collect();
        if lower.len() < 3 {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for win in lower.windows(3) {
            let tri = [win[0], win[1], win[2]];
            if tri.iter().all(|b| !b.is_ascii_control()) && seen.insert(tri) {
                out.push(tri);
                if out.len() >= MAX_TRIGRAMS_PER_FILE {
                    break;
                }
            }
        }
        out
    }
}

impl FileIndexer for TrigramIndexer {
    type Key = [u8; 3];
    type Value = ();

    fn id(&self) -> &'static str {
        "trigrams"
    }

    fn version(&self) -> u32 {
        1
    }

    fn index_file(&self, _path: &str, text: &str) -> Vec<([u8; 3], ())> {
        Self::trigrams_of(text)
            .into_iter()
            .map(|tri| (tri, ()))
            .collect()
    }
}

pub struct TodoIndexer;

impl FileIndexer for TodoIndexer {
    type Key = String;
    type Value = TodoEntry;

    fn id(&self) -> &'static str {
        "todos"
    }

    fn version(&self) -> u32 {
        1
    }

    fn index_file(&self, _path: &str, text: &str) -> Vec<(String, TodoEntry)> {
        let mut out = Vec::new();
        for (line_idx, raw) in text.lines().enumerate() {
            for tag in ["TODO", "FIXME", "HACK", "XXX"] {
                if let Some(pos) = raw.find(tag) {
                    let after = raw[pos + tag.len()..].chars().next();
                    if after.is_none_or(|c| c == ':' || c == '(' || c.is_whitespace()) {
                        out.push((
                            tag.to_string(),
                            TodoEntry {
                                tag: tag.to_string(),
                                line: line_idx,
                                text: raw[pos..].trim().to_string(),
                            },
                        ));
                        break;
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_and_todo_and_trigram_indexers_extract_expected_facts() {
        let src = "use std::path::Path;\n// TODO: refactor parser\nfn parse_token() {}\n";
        let stubs = StubSymbolIndexer.index_file("src/lib.rs", src);
        assert_eq!(stubs.len(), 1);
        assert_eq!(stubs[0].0, "parse_token");
        assert!(stubs[0].1.byte_offset > 0);

        let imports = ImportEdgeIndexer.index_file("src/lib.rs", src);
        assert_eq!(imports.len(), 1);
        assert_eq!(imports[0].0, "std::path::Path");

        let todos = TodoIndexer.index_file("src/lib.rs", src);
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0].0, "TODO");

        let tris = TrigramIndexer::trigrams_of("parse_token");
        assert!(tris.contains(&[b'p', b'a', b'r']));
        assert!(tris.contains(&[b'k', b'e', b'n']));
    }
}
