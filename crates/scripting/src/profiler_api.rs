//! Janet API — Profiler flamegraph hotspots and code coverage overlay.

use evil_janet::*;

use super::conv;
use super::{with_editor, with_editor_try};

unsafe fn summary_to_janet(covered: usize, total: usize, pct: f64) -> Janet {
    unsafe {
        let tbl = janet_table(3);
        janet_table_put(
            tbl,
            conv::keyword("covered"),
            conv::integer(covered as i32),
        );
        janet_table_put(tbl, conv::keyword("total"), conv::integer(total as i32));
        janet_table_put(tbl, conv::keyword("percent"), janet_wrap_number(pct));
        janet_wrap_table(tbl)
    }
}

/// `(coverage/load-lcov text)` → `{:covered :total :percent}`
unsafe extern "C-unwind" fn c_coverage_load_lcov(argc: i32, argv: *mut Janet) -> Janet {
    with_editor_try(|ed| unsafe {
        let text = conv::get_str(argc, argv, 0)
            .ok_or_else(|| "coverage/load-lcov: text required".to_string())?;
        let rep = kernel::profiler::CoverageReport::parse_lcov(&text);
        let (cov, tot, pct) = rep.overall_summary();
        ed.profiler.coverage = rep;
        ed.profiler.show_coverage_gutter = true;
        ed.frame_dirty = true;
        Ok(summary_to_janet(cov, tot, pct))
    })
}

/// `(coverage/file-summary path)` → `{:covered :total :percent}`
unsafe extern "C-unwind" fn c_coverage_file_summary(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(path) = conv::get_str(argc, argv, 0) else {
            return summary_to_janet(0, 0, 0.0);
        };
        let (cov, tot, pct) = ed.profiler.coverage.summary_for_path(&path);
        summary_to_janet(cov, tot, pct)
    })
}

/// `(coverage/clear)` → `:ok`
unsafe extern "C-unwind" fn c_coverage_clear(_argc: i32, _argv: *mut Janet) -> Janet {
    with_editor(|ed| {
        ed.profiler.coverage.clear();
        ed.profiler.show_coverage_gutter = false;
        ed.frame_dirty = true;
        conv::keyword("ok")
    })
}

/// `(profile/load-folded title text)` → array of `{:name :samples :percent}`
unsafe extern "C-unwind" fn c_profile_load_folded(argc: i32, argv: *mut Janet) -> Janet {
    with_editor_try(|ed| unsafe {
        let title = conv::get_str(argc, argv, 0)
            .ok_or_else(|| "profile/load-folded: title required".to_string())?;
        let text = conv::get_str(argc, argv, 1)
            .ok_or_else(|| "profile/load-folded: text required".to_string())?;
        let rep = kernel::profiler::ProfileReport::parse_folded_stacks(title, &text);
        let hotspots = rep.top_hotspots(20);
        ed.profiler.last_profile = Some(rep);
        let arr = janet_array(hotspots.len() as i32);
        for (name, samples, pct) in hotspots {
            let tbl = janet_table(3);
            janet_table_put(tbl, conv::keyword("name"), conv::string(&name));
            janet_table_put(
                tbl,
                conv::keyword("samples"),
                conv::integer(samples as i32),
            );
            janet_table_put(tbl, conv::keyword("percent"), janet_wrap_number(pct));
            janet_array_push(arr, janet_wrap_table(tbl));
        }
        Ok(janet_wrap_array(arr))
    })
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"coverage/load-lcov".as_ptr(),
            cfun: Some(c_coverage_load_lcov),
            documentation: c"(coverage/load-lcov text)\nLoad LCOV coverage text and enable gutter overlay.".as_ptr(),
        },
        JanetReg {
            name: c"coverage/file-summary".as_ptr(),
            cfun: Some(c_coverage_file_summary),
            documentation: c"(coverage/file-summary path)\nReturn {:covered :total :percent} for a file.".as_ptr(),
        },
        JanetReg {
            name: c"coverage/clear".as_ptr(),
            cfun: Some(c_coverage_clear),
            documentation: c"(coverage/clear)\nClear loaded coverage data and disable gutter overlay.".as_ptr(),
        },
        JanetReg {
            name: c"profile/load-folded".as_ptr(),
            cfun: Some(c_profile_load_folded),
            documentation: c"(profile/load-folded title text)\nParse folded stacks and return top hotspots.".as_ptr(),
        },
    ]
}
