//! Integration tests for O(1) `AnalysisHost`, cooperative `CancellationToken`,
//! `ModuleLspRouter`, and revision-validated `RefactorPlan`.

use std::path::{Path, PathBuf};

use kernel::semantic::{
    AnalysisHost, AnalysisSnapshot, ByteTextEdit, FactSource, ModuleLspRouter, RefactorPlan,
    Symbol, SymbolKind, apply_byte_edits,
};

#[test]
fn analysis_host_cancels_stale_passes_and_validates_refactor_plans() {
    let mut host = AnalysisHost::new();
    host.set_file_revision("/repo/src/lib.rs", 1);
    let token = host.cancellation_token();
    assert!(!token.is_cancelled());

    assert!(host.publish_symbols(
        "/repo/src/lib.rs",
        1,
        FactSource::TreeSitter,
        vec![Symbol {
            name: "old_name".into(),
            kind: SymbolKind::Function,
            file: "/repo/src/lib.rs".into(),
            line: 0,
            column: 3,
            documentation: None,
        }],
    ));

    let snap = host.snapshot();
    assert_eq!(snap.symbols("/repo/src/lib.rs").len(), 1);

    let mut plan = RefactorPlan::new("Rename old_name -> new_name");
    plan.add_file_edits(
        "/repo/src/lib.rs",
        Some(1),
        vec![ByteTextEdit {
            start: 3,
            end: 11,
            replacement: "new_name".into(),
        }],
    );
    assert!(plan.validate(&snap).is_ok());
    assert_eq!(
        apply_byte_edits("fn old_name() {}", &plan.files[0].edits).unwrap(),
        "fn new_name() {}"
    );

    host.set_file_revision("/repo/src/lib.rs", 2);
    assert!(token.is_cancelled());
    assert!(plan.validate(&host.snapshot()).is_err());

    let mut router = ModuleLspRouter::new();
    router.set_modules(vec![
        ("root".into(), PathBuf::from("/repo"), "rust".into()),
        ("ui".into(), PathBuf::from("/repo/ui"), "node".into()),
    ]);
    assert_eq!(
        router.route(Path::new("/repo/ui/src/App.tsx"), "typescript").server_key,
        "/repo/ui::typescript"
    );
}
