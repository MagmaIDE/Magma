//! Integration tests for unified `WorkspaceIndex` (stubs, imports, trigrams, TODOs)
//! paired with `Vfs`, `WorkspaceSnapshot`, and `SearchScope`.

use std::path::PathBuf;

use kernel::index::WorkspaceIndex;
use kernel::project::{ContentRoot, ModuleEntity, ModuleId, RootKind, SearchScope, Vfs, WorkspaceSnapshot};

#[test]
fn unified_workspace_index_end_to_end_with_scopes_and_incremental_updates() {
    let mut vfs = Vfs::new();
    let (a, _) = vfs.intern("/repo/crates/core/src/lexer.rs");
    let (b, _) = vfs.intern("/repo/crates/core/tests/lexer_test.rs");
    let (c, _) = vfs.intern("/repo/crates/app/src/main.rs");

    let ws = WorkspaceSnapshot {
        generation: 1,
        root: PathBuf::from("/repo"),
        modules: vec![
            ModuleEntity {
                id: ModuleId(0),
                name: "core".into(),
                root: PathBuf::from("/repo/crates/core"),
                language: "rust".into(),
                content_roots: vec![
                    ContentRoot {
                        path: PathBuf::from("/repo/crates/core/src"),
                        kind: RootKind::Source,
                    },
                    ContentRoot {
                        path: PathBuf::from("/repo/crates/core/tests"),
                        kind: RootKind::Test,
                    },
                ],
                sdk: None,
                facets: vec![],
                deps: vec![],
            },
            ModuleEntity {
                id: ModuleId(1),
                name: "app".into(),
                root: PathBuf::from("/repo/crates/app"),
                language: "rust".into(),
                content_roots: vec![ContentRoot {
                    path: PathBuf::from("/repo/crates/app/src"),
                    kind: RootKind::Source,
                }],
                sdk: None,
                facets: vec![],
                deps: vec![],
            },
        ],
        libraries: vec![],
        toolchains: vec![],
    };

    let mut idx = WorkspaceIndex::new();
    assert!(idx.index_file(
        a,
        "/repo/crates/core/src/lexer.rs",
        "pub struct Lexer {}\n// TODO: optimize scanning\npub fn tokenize_stream() {}\n",
    ));
    // Re-indexing unchanged text is a no-op.
    assert!(!idx.index_file(
        a,
        "/repo/crates/core/src/lexer.rs",
        "pub struct Lexer {}\n// TODO: optimize scanning\npub fn tokenize_stream() {}\n",
    ));
    idx.index_file(
        b,
        "/repo/crates/core/tests/lexer_test.rs",
        "fn test_tokenize_stream() {}\n",
    );
    idx.index_file(
        c,
        "/repo/crates/app/src/main.rs",
        "use core::lexer::Lexer;\nfn main() { tokenize_stream(); }\n",
    );

    let cands = idx.candidate_files("tokenize_stream").unwrap();
    assert_eq!(cands.len(), 3);

    let core_sources = SearchScope::Module(ModuleId(0)).intersect(SearchScope::ProjectSources);
    let syms = idx.search_symbols("tokenize", &core_sources, &vfs, &ws, 10);
    assert_eq!(syms.len(), 1);
    assert_eq!(syms[0].0, a);
    assert_eq!(syms[0].1.name, "tokenize_stream");

    assert_eq!(idx.files_importing("core::lexer::Lexer"), vec![c]);
    assert_eq!(idx.todos_by_tag("TODO").len(), 1);

    idx.remove_file(a);
    assert!(idx.todos_by_tag("TODO").is_empty());
    assert_eq!(idx.candidate_files("tokenize_stream").unwrap().len(), 2);
}
