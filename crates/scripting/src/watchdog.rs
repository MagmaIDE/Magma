//! Execution-time budget guard for in-process Janet evaluation.
//!
//! A single background watchdog thread monitors the active deadline and calls
//! `janet_interpreter_interrupt(vm)` if a Janet fiber overruns its budget,
//! breaking infinite loops (`(while true)`) without spawning threads per call.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use evil_janet::*;

use super::conv;

struct ActiveWatch {
    vm: usize,
    deadline: Instant,
    interrupted: Arc<AtomicBool>,
}

struct WatchdogState {
    active: Option<ActiveWatch>,
}

static WATCHDOG: LazyLock<Arc<(Mutex<WatchdogState>, Condvar)>> = LazyLock::new(|| {
    let pair = Arc::new((Mutex::new(WatchdogState { active: None }), Condvar::new()));
    let worker_pair = pair.clone();
    std::thread::Builder::new()
        .name("magma-janet-watchdog".into())
        .spawn(move || {
            let (lock, cvar) = &*worker_pair;
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                match &state.active {
                    None => {
                        state = cvar.wait(state).unwrap_or_else(|e| e.into_inner());
                    }
                    Some(watch) => {
                        let now = Instant::now();
                        if now >= watch.deadline {
                            let vm_ptr = watch.vm as *mut JanetVM;
                            watch.interrupted.store(true, Ordering::Release);
                            unsafe { janet_interpreter_interrupt(vm_ptr) };
                            state.active = None;
                        } else {
                            let wait_dur = watch.deadline - now;
                            let (guard, _) = cvar
                                .wait_timeout(state, wait_dur)
                                .unwrap_or_else(|e| e.into_inner());
                            state = guard;
                        }
                    }
                }
            }
        })
        .expect("spawn janet watchdog thread");
    pair
});

pub struct ExecutionBudgetGuard {
    vm: *mut JanetVM,
    interrupted: Arc<AtomicBool>,
}

impl ExecutionBudgetGuard {
    pub fn arm(budget: Duration) -> Self {
        let vm = unsafe { janet_local_vm() };
        let interrupted = Arc::new(AtomicBool::new(false));
        let (lock, cvar) = &**WATCHDOG;
        {
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.active = Some(ActiveWatch {
                vm: vm as usize,
                deadline: Instant::now() + budget,
                interrupted: interrupted.clone(),
            });
        }
        cvar.notify_one();
        Self { vm, interrupted }
    }

    pub fn was_interrupted(&self) -> bool {
        self.interrupted.load(Ordering::Acquire)
    }
}

impl Drop for ExecutionBudgetGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &**WATCHDOG;
        {
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.active = None;
        }
        cvar.notify_one();
        if self.interrupted.load(Ordering::Acquire) {
            unsafe { janet_interpreter_interrupt_handled(self.vm) };
        }
    }
}

/// Evaluate `expr` in the current Janet VM with a wall-clock execution budget.
pub fn eval_budgeted(expr: &str, budget: Duration) -> Result<String, String> {
    let guard = ExecutionBudgetGuard::arm(budget);
    let res = super::eval_result(expr);
    let timed_out = guard.was_interrupted();
    drop(guard);
    if timed_out {
        return Err(format!(
            "Janet execution exceeded {}ms budget",
            budget.as_millis()
        ));
    }
    res
}

unsafe extern "C-unwind" fn c_vm_eval_budgeted(argc: i32, argv: *mut Janet) -> Janet {
    let Some(code) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("vm/eval-budgeted requires a code string");
    };
    let ms = (unsafe { conv::get_int(argc, argv, 1) }).unwrap_or(50).max(1) as u64;
    match eval_budgeted(&code, Duration::from_millis(ms)) {
        Ok(val) => conv::string(&val),
        Err(e) => conv::signal_err(&e),
    }
}

pub fn register() -> Vec<JanetReg> {
    vec![JanetReg {
        name: c"vm/eval-budgeted".as_ptr() as *const _,
        cfun: Some(c_vm_eval_budgeted),
        documentation: c"(vm/eval-budgeted code ms) Evaluate Janet code with a timeout budget."
            .as_ptr() as *const _,
    }]
}
