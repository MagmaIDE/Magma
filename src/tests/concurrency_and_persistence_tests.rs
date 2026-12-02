//! Phase 1 regression tests: atomic dirty/open-undo tracking, WorkScheduler
//! panic recovery, VCS-aware index invalidation, versioned atomic persistence,
//! corrupt session quarantine, and crash recovery path preservation.

use std::sync::{Arc, Mutex};

use crate::kernel::scheduler::{WorkEvent, WorkHost, WorkScheduler, WorkSink, WorkStatus};
use crate::kernel::state::id::BufferId;
use crate::kernel::storage::crash_recovery::{recover_from, write_snapshot};
use crate::kernel::storage::workspace::{WORKSPACE_SCHEMA_VERSION, WorkspaceManager};
use crate::kernel::text_engine::Buffer;
use crate::tests::helpers;

struct SyncHost {
    events: Arc<Mutex<Vec<WorkEvent>>>,
}

impl WorkHost for SyncHost {
    fn spawn(&self, job: Box<dyn FnOnce() + Send + 'static>) {
        job();
    }

    fn sink(&self) -> WorkSink {
        let events = self.events.clone();
        WorkSink::new(move |event| {
            events.lock().unwrap_or_else(|e| e.into_inner()).push(event);
        })
    }
}

#[test]
fn buffer_atomic_dirty_and_undo_session_counters_track_lifecycle() {
    let mut b = Buffer::from_string(BufferId(99), "t", "hello");
    b.insert(5, "!");
    assert!(Buffer::any_pending_changes());
    let txns = b.take_pending_changes();
    assert_eq!(txns.len(), 1);

    b.open_undo_session_at(0);
    assert!(Buffer::any_open_undo_session());
    b.close_undo_session();
}

#[test]
fn work_scheduler_catches_panics_and_emits_failed_event() {
    let mut sched = WorkScheduler::new();
    let events = Arc::new(Mutex::new(Vec::new()));
    let host = SyncHost {
        events: events.clone(),
    };

    let id = sched.submit_fn("panicker".into(), &host, |_prog, _cancel| {
        panic!("boom in worker");
    });

    let emitted = events.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(emitted.len(), 1);
    match &emitted[0] {
        WorkEvent::Failed { id: ev_id, error } => {
            assert_eq!(*ev_id, id);
            assert!(
                error.contains("boom in worker"),
                "panic message must surface in WorkEvent::Failed, got: {error}"
            );
            sched.mark_failed(*ev_id, error.clone());
        }
        other => panic!("expected WorkEvent::Failed, got {other:?}"),
    }
    assert!(matches!(sched.status(id), Some(WorkStatus::Failed(_))));
}

#[test]
fn vcs_head_fingerprint_isolates_index_paths_across_branch_switches() {
    let root = std::env::temp_dir().join(format!("magma-vcs-idx-{}", std::process::id()));
    let state_dir = root.join("state");
    let repo = root.join("repo");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(repo.join(".git/refs/heads")).unwrap();
    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(repo.join(".git/refs/heads/main"), "1111111\n").unwrap();
    std::fs::write(repo.join(".git/refs/heads/feature"), "2222222\n").unwrap();

    let repo_str = repo.to_string_lossy().into_owned();
    let p_main = crate::kernel::index::store::index_path_for_root(&repo_str, &state_dir);

    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feature\n").unwrap();
    let p_feature = crate::kernel::index::store::index_path_for_root(&repo_str, &state_dir);

    assert_ne!(
        p_main, p_feature,
        "switching branches on the same root must map to a distinct index path"
    );

    // IndexStore::open_project must reload (not no-op) when HEAD changes on the same root.
    let mut store = crate::kernel::index::IndexStore::default();
    store.open_project(&repo_str);
    store.apply(crate::kernel::index::record_from_text(
        "a.rs",
        1,
        "fn on_feature() {}\n",
    ));
    assert_eq!(store.stats().files, 1);

    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    store.open_project(&repo_str);
    assert_eq!(
        store.stats().files,
        0,
        "branch switch on the same root must invalidate in-memory records from the previous branch"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn session_read_quarantines_corrupt_json_and_rejects_future_schema() {
    let root = std::env::temp_dir().join(format!("magma-sess-quar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".magma")).unwrap();

    // Corrupt JSON is quarantined to session.json.corrupt
    let sess_path = session::session_file(&root);
    std::fs::write(&sess_path, "{ not valid json").unwrap();
    assert!(session::read(&root).is_none());
    assert!(!sess_path.exists());
    assert!(sess_path.with_extension("json.corrupt").exists());

    // Future schema version is rejected cleanly
    std::fs::write(&sess_path, r#"{"schema_version": 999, "buffers": []}"#).unwrap();
    assert!(session::read(&root).is_none());

    // Current schema version round-trips
    let state = session::SessionState {
        focused: Some("src/lib.rs".into()),
        ..Default::default()
    };
    session::write(&root, &state).unwrap();
    let restored = session::read(&root).expect("valid session must restore");
    assert_eq!(restored.schema_version, session::SESSION_SCHEMA_VERSION);
    assert_eq!(restored.focused.as_deref(), Some("src/lib.rs"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn workspace_save_writes_schema_version_and_rejects_future_version() {
    let dir = std::env::temp_dir().join(format!("magma-ws-ver-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut ed = helpers::make_editor();
    WorkspaceManager::save_to(&ed, &dir).unwrap();

    let raw = std::fs::read_to_string(dir.join("workspace.json")).unwrap();
    assert!(raw.contains(&format!("\"schema_version\": {WORKSPACE_SCHEMA_VERSION}")));

    std::fs::write(
        dir.join("workspace.json"),
        r#"{"schema_version": 999, "buffers": [], "command_history": [], "options": {}, "registers": {}, "plugin_state": {}}"#,
    )
    .unwrap();
    let err = WorkspaceManager::restore_from(&mut ed, &dir).unwrap_err();
    assert!(err.contains("unsupported workspace schema version"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn crash_recovery_preserves_original_file_path_on_recovered_buffer() {
    let root = std::env::temp_dir().join(format!("magma-crash-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let session_dir = root.join("sess-1");
    write_snapshot(
        &session_dir,
        "main.rs",
        Some("/repo/src/main.rs"),
        "fn main() {}",
    );

    let mut ed = helpers::make_editor();
    let count = recover_from(&mut ed, &root);
    assert_eq!(count, 1);

    let recovered_path = ed
        .buffers
        .iter()
        .find_map(|(_, arc)| arc.lock().unwrap_or_else(|e| e.into_inner()).path.clone());
    assert_eq!(recovered_path.as_deref(), Some("/repo/src/main.rs"));

    let _ = std::fs::remove_dir_all(&root);
}
