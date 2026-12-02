//! Integration tests for VFS `FileId`, immutable `WorkspaceModel`, and `SearchScope`.

use std::path::Path;

use kernel::project::{DefaultProjectImporter, ProjectImporter, RootKind, SearchScope, open_root};
use kernel::state::Editor;
use kernel::storage::DiskFileSystem;

#[test]
fn detect_populates_immutable_workspace_model_and_scopes() {
    let tmp = std::env::temp_dir().join(format!("magma_wm_int_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("src")).unwrap();
    std::fs::create_dir_all(tmp.join("tests")).unwrap();
    std::fs::create_dir_all(tmp.join("target")).unwrap();
    std::fs::create_dir_all(tmp.join("packages/web/src")).unwrap();
    std::fs::write(
        tmp.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n[workspace]\nmembers = [\"packages/*\"]\n",
    )
    .unwrap();
    std::fs::write(
        tmp.join("packages/web/package.json"),
        r#"{"name":"web","dependencies":{"react":"18.0.0"}}"#,
    )
    .unwrap();

    let mut ed = Editor::new(Box::new(DiskFileSystem));
    open_root(&mut ed, tmp.to_str().unwrap()).unwrap();
    ed.project_manager.detect(tmp.to_str().unwrap());

    let snap = ed.project_manager.project.workspace_model.snapshot();
    assert_eq!(snap.generation, 1);
    assert_eq!(snap.modules.len(), 2);
    assert_eq!(snap.modules[0].language, "rust");
    assert_eq!(snap.modules[1].language, "node");
    assert!(snap.modules[1].facets.iter().any(|f| f.id == "react"));

    assert_eq!(
        snap.root_kind_for_path(Path::new("src/main.rs")),
        Some(RootKind::Source)
    );
    assert_eq!(
        snap.root_kind_for_path(Path::new("tests/it.rs")),
        Some(RootKind::Test)
    );
    assert!(snap.is_excluded(Path::new("target/debug/demo")));

    let (src_id, _) = ed.project_manager.project.vfs.intern("src/main.rs");
    let (test_id, _) = ed.project_manager.project.vfs.intern("tests/it.rs");
    let (web_id, _) = ed
        .project_manager
        .project
        .vfs
        .intern("packages/web/src/index.tsx");
    let sources = SearchScope::ProjectSources.filter_vfs(&ed.project_manager.project.vfs, &snap);
    assert!(sources.contains(&src_id));
    assert!(sources.contains(&web_id));
    assert!(!sources.contains(&test_id));

    let imported = DefaultProjectImporter.import(&tmp, &[]);
    assert_eq!(imported.modules.len(), 2);

    let _ = std::fs::remove_dir_all(&tmp);
}
