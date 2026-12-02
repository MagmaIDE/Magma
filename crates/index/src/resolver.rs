//! In-house cross-file symbol resolution and non-LSP reference search
//! backed by `WorkspaceIndex` (stubs, imports, trigrams) and `Vfs`.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use project::{FileId, SearchScope, Vfs, WorkspaceSnapshot};

use crate::builtin_indexers::StubEntry;
use crate::workspace_index::WorkspaceIndex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionConfidence {
    SameFile,
    ImportedModule,
    WorkspaceStub,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDefinition {
    pub file_id: FileId,
    pub path: String,
    pub line: usize,
    pub name: String,
    pub kind: String,
    pub confidence: ResolutionConfidence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedReference {
    pub file_id: FileId,
    pub path: String,
    pub line: usize,
    pub column: usize,
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn resolve_import_candidate_paths(from_path: &str, import_target: &str) -> Vec<String> {
    let mut out = Vec::new();
    let parent = Path::new(from_path).parent().unwrap_or_else(|| Path::new(""));

    // TypeScript / JavaScript relative imports: "./foo", "../bar"
    if import_target.starts_with('.') {
        let joined = normalize_path(&parent.join(import_target));
        for ext in ["", ".ts", ".tsx", ".js", ".jsx", "/index.ts", "/index.js"] {
            out.push(format!("{joined}{ext}"));
        }
        return out;
    }

    // Rust module imports: "crate::a::b::Sym" or "super::b::Sym" or "self::b"
    if import_target.contains("::") {
        let segs: Vec<&str> = import_target.split("::").collect();
        let mod_segs = match segs.first().copied() {
            Some("crate") => &segs[1..],
            Some("self") => &segs[1..],
            Some("super") => &segs[1..],
            _ => &segs[..],
        };
        for trim in [1usize, 0usize] {
            if mod_segs.len() > trim {
                let rel = mod_segs[..mod_segs.len() - trim].join("/");
                out.push(format!("src/{rel}.rs"));
                out.push(format!("src/{rel}/mod.rs"));
                out.push(format!("{rel}.rs"));
                out.push(format!("{rel}/mod.rs"));
            }
        }
    }
    out
}

fn normalize_path(path: &Path) -> String {
    let mut stack: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                stack.pop();
            }
            std::path::Component::Normal(s) => stack.push(s.to_string_lossy().into_owned()),
            std::path::Component::RootDir => stack.push("/".to_string()),
            std::path::Component::Prefix(p) => stack.push(p.as_os_str().to_string_lossy().into_owned()),
        }
    }
    if stack.first().map(String::as_str) == Some("/") {
        format!("/{}", stack[1..].join("/"))
    } else {
        stack.join("/")
    }
}

/// Resolve `ident` referenced from `from_file` without requiring an LSP server.
/// Priority: same-file definitions -> imported module definitions -> scoped workspace stubs.
pub fn resolve_definition(
    index: &WorkspaceIndex,
    vfs: &Vfs,
    ws: &WorkspaceSnapshot,
    scope: &SearchScope,
    from_file: FileId,
    ident: &str,
) -> Vec<ResolvedDefinition> {
    let mut results = Vec::new();
    let entries = index.symbols.get(&ident.to_string());
    if entries.is_empty() {
        return results;
    }

    // 1. Same-file definitions
    for (fid, stub) in entries {
        if *fid == from_file
            && let Some(path) = vfs.path_of(*fid)
        {
            results.push(to_def(*fid, path, stub, ResolutionConfidence::SameFile));
        }
    }
    if !results.is_empty() {
        return results;
    }

    // 2. Imported module definitions (Rust `use`/`mod` and TS/JS `import`)
    let mut imported_files: HashSet<FileId> = HashSet::new();
    if let Some(from_path) = vfs.path_of(from_file) {
        for (target, edges) in index.imports.iter() {
            if !edges.iter().any(|(fid, _)| *fid == from_file) {
                continue;
            }
            for cand in resolve_import_candidate_paths(from_path, target) {
                if let Some(fid) = vfs.id_of(&cand) {
                    imported_files.insert(fid);
                } else {
                    // Also match suffix for workspace-rooted paths like crates/foo/src/bar.rs
                    let suffix = format!("/{cand}");
                    for (fid, _) in entries {
                        if let Some(p) = vfs.path_of(*fid)
                            && (p == cand || p.ends_with(&suffix))
                        {
                            imported_files.insert(*fid);
                        }
                    }
                }
            }
        }
    }
    for (fid, stub) in entries {
        if imported_files.contains(fid)
            && let Some(path) = vfs.path_of(*fid)
            && scope.contains(*fid, Path::new(path), ws)
        {
            results.push(to_def(
                *fid,
                path,
                stub,
                ResolutionConfidence::ImportedModule,
            ));
        }
    }
    if !results.is_empty() {
        return results;
    }

    // 3. Fallback: scoped workspace stub match
    for (fid, stub) in entries {
        if let Some(path) = vfs.path_of(*fid)
            && scope.contains(*fid, Path::new(path), ws)
        {
            results.push(to_def(*fid, path, stub, ResolutionConfidence::WorkspaceStub));
        }
    }
    results
}

fn to_def(
    file_id: FileId,
    path: &str,
    stub: &StubEntry,
    confidence: ResolutionConfidence,
) -> ResolvedDefinition {
    ResolvedDefinition {
        file_id,
        path: path.to_string(),
        line: stub.line,
        name: stub.name.clone(),
        kind: stub.kind.clone(),
        confidence,
    }
}

/// Non-LSP Find Usages: narrow candidate files via `WorkspaceIndex` trigrams,
/// then return exact word-boundary identifier occurrences across `file_texts`.
pub fn find_references(
    index: &WorkspaceIndex,
    vfs: &Vfs,
    ws: &WorkspaceSnapshot,
    scope: &SearchScope,
    file_texts: &HashMap<FileId, String>,
    ident: &str,
) -> Vec<ResolvedReference> {
    if ident.is_empty() {
        return Vec::new();
    }
    let candidates: Vec<FileId> = match index.candidate_files(ident) {
        Some(ids) => ids.into_iter().collect(),
        None => file_texts.keys().copied().collect(),
    };
    let needle = ident.as_bytes();
    let mut out = Vec::new();

    for fid in candidates {
        let Some(path) = vfs.path_of(fid) else {
            continue;
        };
        if !scope.contains(fid, Path::new(path), ws) {
            continue;
        }
        let Some(text) = file_texts.get(&fid) else {
            continue;
        };
        for (line_idx, line) in text.lines().enumerate() {
            let bytes = line.as_bytes();
            if bytes.len() < needle.len() {
                continue;
            }
            let mut i = 0;
            while i + needle.len() <= bytes.len() {
                if &bytes[i..i + needle.len()] == needle {
                    let left_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
                    let right_ok =
                        i + needle.len() == bytes.len() || !is_ident_byte(bytes[i + needle.len()]);
                    if left_ok && right_ok {
                        out.push(ResolvedReference {
                            file_id: fid,
                            path: path.to_string(),
                            line: line_idx + 1,
                            column: i,
                        });
                        i += needle.len();
                        continue;
                    }
                }
                i += 1;
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path).then(a.line.cmp(&b.line)).then(a.column.cmp(&b.column)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use project::WorkspaceModel;

    #[test]
    fn resolves_rust_and_typescript_imports_and_finds_non_lsp_references() {
        let mut vfs = Vfs::new();
        let ws = WorkspaceModel::new().snapshot();
        let mut index = WorkspaceIndex::new();
        let mut texts = HashMap::new();

        let (rust_def, _) = vfs.intern("src/math.rs");
        let rust_def_src = "pub fn compute_hash(x: u64) -> u64 { x }\n";
        index.index_file(rust_def, "src/math.rs", rust_def_src);
        texts.insert(rust_def, rust_def_src.to_string());

        let (rust_use, _) = vfs.intern("src/main.rs");
        let rust_use_src = "use crate::math::compute_hash;\nfn main() { compute_hash(1); }\n";
        index.index_file(rust_use, "src/main.rs", rust_use_src);
        texts.insert(rust_use, rust_use_src.to_string());

        let (ts_def, _) = vfs.intern("web/util.ts");
        let ts_def_src = "export function formatDate(d: number) { return d; }\n";
        index.index_file(ts_def, "web/util.ts", ts_def_src);
        texts.insert(ts_def, ts_def_src.to_string());

        let (ts_use, _) = vfs.intern("web/app.ts");
        let ts_use_src = "import { formatDate } from \"./util\";\nformatDate(42);\n";
        index.index_file(ts_use, "web/app.ts", ts_use_src);
        texts.insert(ts_use, ts_use_src.to_string());

        let r_defs = resolve_definition(&index, &vfs, &ws, &SearchScope::All, rust_use, "compute_hash");
        assert_eq!(r_defs.len(), 1);
        assert_eq!(r_defs[0].path, "src/math.rs");
        assert_eq!(r_defs[0].confidence, ResolutionConfidence::ImportedModule);

        let ts_defs = resolve_definition(&index, &vfs, &ws, &SearchScope::All, ts_use, "formatDate");
        assert_eq!(ts_defs.len(), 1);
        assert_eq!(ts_defs[0].path, "web/util.ts");
        assert_eq!(ts_defs[0].confidence, ResolutionConfidence::ImportedModule);

        let refs = find_references(&index, &vfs, &ws, &SearchScope::All, &texts, "compute_hash");
        assert_eq!(refs.len(), 3);
        assert_eq!(refs[0].path, "src/main.rs");
        assert_eq!(refs[2].path, "src/math.rs");
    }
}
