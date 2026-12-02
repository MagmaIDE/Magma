#![cfg(feature = "janet")]

use std::time::{Duration, Instant};

use kernel::state::Editor;
use kernel::storage::disk::DiskFileSystem;

#[test]
fn watchdog_interrupts_infinite_loop_and_recovers_vm() {
    let _lock = scripting::JANET_VM_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
    scripting::init(&mut ed);

    let t0 = Instant::now();
    let res = scripting::scoped_editor(&mut ed, || {
        scripting::eval_budgeted("(while true (+ 1 1))", Duration::from_millis(40))
    });
    let elapsed = t0.elapsed();

    assert!(res.is_err(), "infinite loop must be interrupted");
    assert!(
        elapsed < Duration::from_secs(2),
        "watchdog must break infinite loop promptly, took {:?}",
        elapsed
    );

    let ok = scripting::scoped_editor(&mut ed, || {
        scripting::eval_budgeted("(+ 20 22)", Duration::from_millis(200))
    });
    assert_eq!(ok.as_deref(), Ok("42"));
}
