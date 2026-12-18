//! Janet JSON encode/decode bridge backed by `serde_json`.
//!
//! Available in both the editor VM and standalone `magma --janet` scripts:
//!   (json/decode str) → Janet value (table/array/string/number/bool/nil)
//!   (json/encode val) → JSON string

use super::conv;
use evil_janet::*;
use serde_json::{Map, Number, Value};

unsafe fn json_to_janet(val: &Value) -> Janet {
    unsafe {
        match val {
            Value::Null => conv::nil(),
            Value::Bool(b) => conv::boolean(*b),
            Value::Number(n) => {
                if let Some(f) = n.as_f64() {
                    janet_wrap_number(f)
                } else {
                    conv::nil()
                }
            }
            Value::String(s) => conv::string(s),
            Value::Array(items) => {
                let arr = janet_array(items.len() as i32);
                for item in items {
                    janet_array_push(arr, json_to_janet(item));
                }
                janet_wrap_array(arr)
            }
            Value::Object(map) => {
                let tbl = janet_table(map.len() as i32);
                for (k, v) in map {
                    janet_table_put(tbl, conv::string(k), json_to_janet(v));
                }
                janet_wrap_table(tbl)
            }
        }
    }
}

unsafe fn janet_str_of(v: Janet) -> Option<String> {
    unsafe {
        let ty = janet_type(v);
        if ty == JanetType_JANET_STRING
            || ty == JanetType_JANET_KEYWORD
            || ty == JanetType_JANET_SYMBOL
        {
            let ptr = janet_unwrap_string(v);
            if !ptr.is_null() {
                return Some(
                    std::ffi::CStr::from_ptr(ptr as *const std::ffi::c_char)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        None
    }
}

unsafe fn janet_to_json(v: Janet) -> Result<Value, String> {
    unsafe {
        let ty = janet_type(v);
        if ty == JanetType_JANET_NIL {
            return Ok(Value::Null);
        }
        if ty == JanetType_JANET_BOOLEAN {
            return Ok(Value::Bool(janet_unwrap_boolean(v) != 0));
        }
        if ty == JanetType_JANET_NUMBER {
            let n = janet_unwrap_number(v);
            if n.fract() == 0.0 && n >= (i64::MIN as f64) && n <= (i64::MAX as f64) {
                return Ok(Value::Number(Number::from(n as i64)));
            }
            return Number::from_f64(n)
                .map(Value::Number)
                .ok_or_else(|| "json/encode: non-finite number".to_string());
        }
        if let Some(s) = janet_str_of(v) {
            return Ok(Value::String(s));
        }
        if ty == JanetType_JANET_ARRAY || ty == JanetType_JANET_TUPLE {
            let mut items: *const Janet = std::ptr::null();
            let mut len: i32 = 0;
            if janet_indexed_view(v, &mut items, &mut len) != 0 && !items.is_null() {
                let mut out = Vec::with_capacity(len.max(0) as usize);
                for idx in 0..len.max(0) as usize {
                    out.push(janet_to_json(*items.add(idx))?);
                }
                return Ok(Value::Array(out));
            }
            return Ok(Value::Array(Vec::new()));
        }
        if ty == JanetType_JANET_TABLE || ty == JanetType_JANET_STRUCT {
            let mut kvs: *const JanetKV = std::ptr::null();
            let mut len: i32 = 0;
            let mut cap: i32 = 0;
            if janet_dictionary_view(v, &mut kvs, &mut len, &mut cap) != 0 && !kvs.is_null() {
                let mut map = Map::with_capacity(len.max(0) as usize);
                for idx in 0..cap.max(0) as usize {
                    let kv = *kvs.add(idx);
                    if janet_checktype(kv.key, JanetType_JANET_NIL) != 0 {
                        continue;
                    }
                    let key = janet_str_of(kv.key)
                        .ok_or_else(|| "json/encode: object keys must be strings or keywords".to_string())?;
                    map.insert(key, janet_to_json(kv.value)?);
                }
                return Ok(Value::Object(map));
            }
            return Ok(Value::Object(Map::new()));
        }
        Err("json/encode: unsupported Janet value type".to_string())
    }
}

unsafe extern "C-unwind" fn c_json_decode(argc: i32, argv: *mut Janet) -> Janet {
    let Some(raw) = (unsafe { conv::get_str(argc, argv, 0) }) else {
        conv::signal_err("json/decode requires a JSON string");
    };
    match serde_json::from_str::<Value>(&raw) {
        Ok(val) => unsafe { json_to_janet(&val) },
        Err(e) => conv::signal_err(&format!("json/decode: {e}")),
    }
}

unsafe extern "C-unwind" fn c_json_encode(argc: i32, argv: *mut Janet) -> Janet {
    if argc < 1 {
        conv::signal_err("json/encode requires a value");
    }
    let val = unsafe { *argv };
    match unsafe { janet_to_json(val) } {
        Ok(json) => conv::string(&json.to_string()),
        Err(e) => conv::signal_err(&e),
    }
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"json/decode".as_ptr() as *const _,
            cfun: Some(c_json_decode as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Parse a JSON string into Janet values".as_ptr() as *const _,
        },
        JanetReg {
            name: c"json/encode".as_ptr() as *const _,
            cfun: Some(c_json_encode as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Serialize a Janet value into a JSON string".as_ptr() as *const _,
        },
    ]
}
