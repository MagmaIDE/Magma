//! Standalone Janet script runner (`magma --janet <script> [args...]`).
//!
//! Boots a clean Janet core environment without editor state so bundled tools
//! (such as `jlsp`) run directly on Magma's embedded Janet VM with real
//! stdio and relative `(import ...)` resolution.

#[cfg(feature = "janet")]
pub fn run_script(script_path: &str, args: &[String]) -> Result<(), String> {
    use evil_janet::*;
    use std::ffi::CString;

    unsafe {
        janet_init();
        let env = janet_core_env(std::ptr::null_mut());

        // Expose JSON encoding/decoding to standalone scripts.
        let mut regs = super::json_api::register();
        regs.push(JanetReg {
            name: std::ptr::null(),
            cfun: None,
            documentation: std::ptr::null(),
        });
        janet_cfuns(env, c"".as_ptr() as *const _, regs.as_ptr());

        // Populate (dyn :args) with [script_path, ...args], matching the janet CLI.
        let jargs = janet_array((args.len() + 1) as i32);
        janet_array_push(jargs, crate::conv::string(script_path));
        for a in args {
            janet_array_push(jargs, crate::conv::string(a));
        }
        janet_setdyn(c"args".as_ptr(), janet_wrap_array(jargs));

        let escaped = script_path.replace('\\', "\\\\").replace('"', "\\\"");
        let bootstrap = format!(
            "(try (dofile \"{escaped}\") ([err fib] (debug/stacktrace fib err \"\") (os/exit 1)))"
        );
        let c_src = CString::new(bootstrap).map_err(|e| e.to_string())?;
        let c_name = CString::new(script_path).map_err(|e| e.to_string())?;
        let mut out = std::mem::MaybeUninit::<Janet>::zeroed();
        let status = janet_dostring(env, c_src.as_ptr(), c_name.as_ptr(), out.as_mut_ptr());
        let err_msg = if status != 0 {
            Some(crate::describe_janet(out.assume_init()))
        } else {
            None
        };
        janet_deinit();
        match err_msg {
            Some(msg) => Err(msg),
            None => Ok(()),
        }
    }
}

#[cfg(not(feature = "janet"))]
pub fn run_script(_script_path: &str, _args: &[String]) -> Result<(), String> {
    Err("Magma was built without the 'janet' feature".to_string())
}
