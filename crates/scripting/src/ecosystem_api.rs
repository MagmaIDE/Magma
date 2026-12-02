//! Janet API for the quickfix list.

use super::conv;
use super::with_editor;
use evil_janet::*;
use kernel::task::QuickfixEntry;

/// (quickfix/set [{:filename f :line l :col c :message m} ...])
/// Replaces the find-in-files result list.  Accepts arrays or tuples of tables
/// or structs.  Compatibility contract: grep.janet writes its hits here.
unsafe extern "C-unwind" fn c_quickfix_set(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        if argc < 1 {
            ed.search.set_results(Vec::new());
            return conv::nil();
        }
        let v = *argv.add(0);
        let entries = ds_iter(v).filter_map(|item| parse_qf_entry(item)).collect();
        ed.search.set_results(entries);
        conv::nil()
    })
}

/// (quickfix/get) → [{:filename f :line l :col c :message m} ...]
unsafe extern "C-unwind" fn c_quickfix_get(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let arr = janet_array(ed.search.results.len() as i32);
        for entry in &ed.search.results {
            let tbl = janet_table(4);
            janet_table_put(
                tbl,
                conv::keyword("filename"),
                conv::string(&entry.filename),
            );
            janet_table_put(tbl, conv::keyword("line"), conv::integer(entry.line as i32));
            janet_table_put(tbl, conv::keyword("col"), conv::integer(entry.col as i32));
            janet_table_put(tbl, conv::keyword("message"), conv::string(&entry.message));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        janet_wrap_array(arr)
    })
}

unsafe fn ds_get_str(ds: Janet, key: &str) -> Option<String> {
    unsafe {
        let v = janet_in(ds, conv::keyword(key));
        if janet_checktype(v, JanetType_JANET_STRING) != 0
            || janet_checktype(v, JanetType_JANET_KEYWORD) != 0
        {
            let ptr = janet_unwrap_string(v);
            if !ptr.is_null() {
                let cstr = std::ffi::CStr::from_ptr(ptr as *const std::ffi::c_char);
                return Some(cstr.to_string_lossy().into_owned());
            }
        }
        None
    }
}

unsafe fn ds_get_int(ds: Janet, key: &str) -> Option<i32> {
    unsafe {
        let v = janet_in(ds, conv::keyword(key));
        if janet_checktype(v, JanetType_JANET_NUMBER) != 0 {
            return Some(janet_unwrap_integer(v));
        }
        None
    }
}

unsafe fn ds_iter(v: Janet) -> Box<dyn Iterator<Item = Janet>> {
    unsafe {
        if janet_checktype(v, JanetType_JANET_ARRAY) != 0 {
            let arr = janet_unwrap_array(v);
            let count = (*arr).count as usize;
            let data = (*arr).data;
            Box::new((0..count).map(move |i| *data.add(i)))
        } else if janet_checktype(v, JanetType_JANET_TUPLE) != 0 {
            let tup = janet_unwrap_tuple(v);
            let head = &*janet_tuple_head(tup);
            let count = head.length as usize;
            Box::new((0..count).map(move |i| *tup.add(i)))
        } else {
            Box::new(std::iter::empty())
        }
    }
}

unsafe fn parse_qf_entry(item: Janet) -> Option<QuickfixEntry> {
    unsafe {
        let is_ds = janet_checktype(item, JanetType_JANET_TABLE) != 0
            || janet_checktype(item, JanetType_JANET_STRUCT) != 0;
        if !is_ds {
            return None;
        }
        let filename = ds_get_str(item, "filename").unwrap_or_default();
        let line = ds_get_int(item, "line").unwrap_or(1).max(1) as usize;
        let col = ds_get_int(item, "col").unwrap_or(1).max(1) as usize;
        let message = ds_get_str(item, "message").unwrap_or_default();
        Some(QuickfixEntry {
            filename,
            line,
            col,
            message,
            ..Default::default()
        })
    }
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"quickfix/set".as_ptr() as *const _,
            cfun: Some(c_quickfix_set as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Replace the quickfix list with [{:filename :line :col :message} ...]"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"quickfix/get".as_ptr() as *const _,
            cfun: Some(c_quickfix_get as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return the quickfix list as [{:filename :line :col :message} ...]"
                .as_ptr() as *const _,
        },
    ]
}
