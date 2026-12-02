//! Janet API — executable `.http` client parsing, Test Explorer, and LCOV coverage.

use evil_janet::*;
use kernel::state::devtools::{
    HttpRequestSpec, TestStatus, discover_tests_in_text, parse_http_requests, parse_lcov,
    request_at_line,
};

use super::conv;
use super::with_editor;

unsafe fn request_to_janet(req: &HttpRequestSpec) -> Janet {
    unsafe {
        let tbl = janet_table(7);
        janet_table_put(
            tbl,
            conv::keyword("name"),
            req.name
                .as_deref()
                .map(conv::string)
                .unwrap_or_else(conv::nil),
        );
        janet_table_put(tbl, conv::keyword("method"), conv::string(&req.method));
        janet_table_put(tbl, conv::keyword("url"), conv::string(&req.url));
        let hdrs = janet_table(req.headers.len() as i32);
        for (k, v) in &req.headers {
            janet_table_put(hdrs, conv::string(k), conv::string(v));
        }
        janet_table_put(tbl, conv::keyword("headers"), janet_wrap_table(hdrs));
        janet_table_put(tbl, conv::keyword("body"), conv::string(&req.body));
        janet_table_put(
            tbl,
            conv::keyword("start-line"),
            conv::integer(req.start_line as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("end-line"),
            conv::integer(req.end_line as i32),
        );
        janet_wrap_table(tbl)
    }
}

/// `(http/parse-requests text)` → array of request spec tables
unsafe extern "C-unwind" fn c_http_parse_requests(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|_ed| unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let reqs = parse_http_requests(&text);
        let arr = janet_array(reqs.len() as i32);
        for r in &reqs {
            janet_array_push(arr, request_to_janet(r));
        }
        janet_wrap_array(arr)
    })
}

/// `(http/request-at-line text line)` → request spec table or nil
unsafe extern "C-unwind" fn c_http_request_at_line(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|_ed| unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(line) = conv::get_int(argc, argv, 1) else {
            return conv::nil();
        };
        match request_at_line(&text, line.max(0) as usize) {
            Some(req) => request_to_janet(&req),
            None => conv::nil(),
        }
    })
}

/// `(test/discover-buffer buf-id &opt language)` → array of test item tables
unsafe extern "C-unwind" fn c_test_discover_buffer(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let key = buf_id as usize;
        let Some(arc) = ed.buffers.get(key) else {
            return janet_wrap_array(janet_array(0));
        };
        let (file, text) = {
            let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
            let file = buf.path.clone().unwrap_or_else(|| buf.name.clone());
            (file, buf.slice(0, buf.len()).to_string())
        };
        let lang = conv::get_opt_str(argc, argv, 1)
            .flatten()
            .or_else(|| ed.ts_languages.get(&key).cloned())
            .unwrap_or_default();
        let discovered = discover_tests_in_text(&file, &lang, &text);
        let arr = janet_array(discovered.len() as i32);
        for item in &discovered {
            let tbl = janet_table(6);
            janet_table_put(tbl, conv::keyword("id"), conv::string(&item.id));
            janet_table_put(tbl, conv::keyword("name"), conv::string(&item.name));
            janet_table_put(tbl, conv::keyword("file"), conv::string(&item.file));
            janet_table_put(tbl, conv::keyword("line"), conv::integer(item.line as i32));
            janet_table_put(tbl, conv::keyword("runner"), conv::string(&item.runner));
            janet_table_put(
                tbl,
                conv::keyword("status"),
                conv::string(item.status.as_str()),
            );
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        ed.tests_mut().upsert_for_file(&file, discovered);
        janet_wrap_array(arr)
    })
}

/// `(test/set-status id status)` → bool
unsafe extern "C-unwind" fn c_test_set_status(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(id) = conv::get_str(argc, argv, 0) else {
            return conv::boolean(false);
        };
        let Some(status_s) = conv::get_str(argc, argv, 1) else {
            return conv::boolean(false);
        };
        let Some(status) = TestStatus::parse(&status_s) else {
            return conv::boolean(false);
        };
        conv::boolean(ed.tests_mut().set_status(&id, status))
    })
}

/// `(test/summary)` → `{:passed :failed :total}`
unsafe extern "C-unwind" fn c_test_summary(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let (passed, failed, total) = ed.tests().summary();
        let tbl = janet_table(3);
        janet_table_put(tbl, conv::keyword("passed"), conv::integer(passed as i32));
        janet_table_put(tbl, conv::keyword("failed"), conv::integer(failed as i32));
        janet_table_put(tbl, conv::keyword("total"), conv::integer(total as i32));
        janet_wrap_table(tbl)
    })
}

/// `(coverage/parse-lcov text)` → table `{file -> [[line hits] ...]}`
unsafe extern "C-unwind" fn c_coverage_parse_lcov(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|_ed| unsafe {
        let Some(text) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_table(janet_table(0));
        };
        let parsed = parse_lcov(&text);
        let tbl = janet_table(parsed.len() as i32);
        for (file, entries) in parsed {
            let arr = janet_array(entries.len() as i32);
            for (ln, hits) in entries {
                let pair = janet_array(2);
                janet_array_push(pair, conv::integer(ln as i32));
                janet_array_push(pair, conv::integer(hits as i32));
                janet_array_push(arr, janet_wrap_array(pair));
            }
            janet_table_put(tbl, conv::string(&file), janet_wrap_array(arr));
        }
        janet_wrap_table(tbl)
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"http/parse-requests".as_ptr(),
            cfun: Some(c_http_parse_requests),
            documentation: c"(http/parse-requests text)\nParse .http/.rest request blocks.".as_ptr(),
        },
        JanetReg {
            name: c"http/request-at-line".as_ptr(),
            cfun: Some(c_http_request_at_line),
            documentation: c"(http/request-at-line text line)\nFind the HTTP request block at 0-based line.".as_ptr(),
        },
        JanetReg {
            name: c"test/discover-buffer".as_ptr(),
            cfun: Some(c_test_discover_buffer),
            documentation: c"(test/discover-buffer buf-id &opt language)\nDiscover tests in a buffer and register them in the Test Explorer.".as_ptr(),
        },
        JanetReg {
            name: c"test/set-status".as_ptr(),
            cfun: Some(c_test_set_status),
            documentation: c"(test/set-status id status)\nUpdate a test item's status (passed, failed, running, skipped, unknown).".as_ptr(),
        },
        JanetReg {
            name: c"test/summary".as_ptr(),
            cfun: Some(c_test_summary),
            documentation: c"(test/summary)\nReturn {:passed :failed :total} test counts.".as_ptr(),
        },
        JanetReg {
            name: c"coverage/parse-lcov".as_ptr(),
            cfun: Some(c_coverage_parse_lcov),
            documentation: c"(coverage/parse-lcov text)\nParse LCOV coverage data into per-file [line hits] lists.".as_ptr(),
        },
    ]
}
