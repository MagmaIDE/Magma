#![cfg(feature = "janet")]

use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

use kernel::runtime::{BackgroundHandle, process_background_event};
use kernel::state::Editor;
use kernel::storage::DiskFileSystem;

#[test]
fn fs_read_and_write_async_dispatch_off_foreground() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("magma_fs_async_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("sample.txt");
    let path_str = path.to_string_lossy().replace('\\', "/");

    let rt = Arc::new(Runtime::new().unwrap());
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut ed = Editor::new(Box::new(DiskFileSystem));
    ed.background = Some(BackgroundHandle::new(rt, tx));
    scripting::init(&mut ed);

    let write_res = scripting::scoped_editor(&mut ed, || {
        scripting::eval(&format!(
            r#"(assert (>= (editor/fs-write-async "{path_str}" "hello async") 1))"#
        ))
    });
    assert_eq!(write_res, "ok", "fs-write-async failed: {write_res}");

    let ev = rx.blocking_recv().expect("FileWriteResult");
    process_background_event(&mut ed, ev);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello async");

    let read_res = scripting::scoped_editor(&mut ed, || {
        scripting::eval(&format!(
            r#"(assert (>= (editor/fs-read-async "{path_str}") 1))"#
        ))
    });
    assert_eq!(read_res, "ok", "fs-read-async failed: {read_res}");

    let ev = rx.blocking_recv().expect("FileReadResult");
    let loaded_content = match &ev {
        kernel::runtime::BackgroundEvent::FileReadResult { content, .. } => {
            content.clone().unwrap_or_default()
        }
        other => panic!("unexpected event: {other:?}"),
    };
    process_background_event(&mut ed, ev);
    assert_eq!(loaded_content, "hello async");

    let _ = std::fs::remove_dir_all(&dir);
}
