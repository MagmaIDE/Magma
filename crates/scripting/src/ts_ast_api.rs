//! Janet PSI/AST and syntax-error API for tree-sitter.
//!
//! Gives pure-Janet language plugins direct structural access to parsed trees
//! without spawning external tools:
//!   (ts/syntax-errors buf-id)            → [[line col end-line end-col msg] ...]
//!   (ts/syntax-errors-text lang text)    → [[line col end-line end-col msg] ...]
//!   (ts/query-text lang text query)      → [[start end capture] ...] or nil
//!   (ts/node-at buf-id byte-offset)      → {:kind :start :end :start-line ...} or nil

use super::conv;
use super::with_editor;
use evil_janet::*;
use kernel::semantic::ts_registry;
use streaming_iterator::StreamingIterator;

const MAX_NODE_TEXT_BYTES: usize = 256;
const MAX_MATCH_TEXT_BYTES: usize = 1024;

struct SyntaxErr {
    line: usize,
    col: usize,
    end_line: usize,
    end_col: usize,
    message: String,
}

fn collect_syntax_errors(node: tree_sitter::Node<'_>, out: &mut Vec<SyntaxErr>) {
    if node.is_missing() {
        let start = node.start_position();
        let end = node.end_position();
        out.push(SyntaxErr {
            line: start.row + 1,
            col: start.column,
            end_line: end.row + 1,
            end_col: end.column,
            message: format!("Missing {}", node.kind()),
        });
        return;
    }
    if node.is_error() {
        let start = node.start_position();
        let end = node.end_position();
        out.push(SyntaxErr {
            line: start.row + 1,
            col: start.column,
            end_line: end.row + 1,
            end_col: end.column,
            message: "Syntax error".to_string(),
        });
        return;
    }
    if !node.has_error() {
        return;
    }
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            collect_syntax_errors(cursor.node(), out);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

fn parse_with_lang(lang_name: &str, text: &str) -> Option<tree_sitter::Tree> {
    let language = ts_registry::with_language_map(|map| map.get(lang_name).cloned())?;
    let mut parser = ts_registry::new_parser_for(&language).ok()?;
    parser.parse(text.as_bytes(), None)
}

unsafe fn errors_to_janet(errors: &[SyntaxErr]) -> Janet {
    unsafe {
        let arr = janet_array(errors.len() as i32);
        for e in errors {
            let entry = janet_array(5);
            janet_array_push(entry, conv::integer(e.line as i32));
            janet_array_push(entry, conv::integer(e.col as i32));
            janet_array_push(entry, conv::integer(e.end_line as i32));
            janet_array_push(entry, conv::integer(e.end_col as i32));
            janet_array_push(entry, conv::string(&e.message));
            janet_array_push(arr, janet_wrap_array(entry));
        }
        janet_wrap_array(arr)
    }
}

fn buffer_text_and_tree(
    ed: &mut kernel::state::Editor,
    buf_id: usize,
) -> Option<(String, tree_sitter::Tree)> {
    let lang_name = ed.ts_languages.get(&buf_id)?.clone();
    let arc = ed.buffers.get(buf_id)?;
    let (text, rev, seq) = {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        (buf.slice(0, buf.len()).to_string(), buf.revision(), buf.txn_seq())
    };
    if let Some(cached) = ed.ts_trees.get(&buf_id)
        && cached.revision == rev
        && cached.txn_seq == seq
    {
        return Some((text, cached.tree.clone()));
    }
    let tree = parse_with_lang(&lang_name, &text)?;
    ed.ts_trees.insert(
        buf_id,
        ts_registry::TsTreeState {
            revision: rev,
            txn_seq: seq,
            tree: tree.clone(),
        },
    );
    Some((text, tree))
}

unsafe extern "C-unwind" fn c_ts_syntax_errors(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0).map(|n| n as usize) else {
            return janet_wrap_array(janet_array(0));
        };
        let Some((_text, tree)) = buffer_text_and_tree(ed, buf_id) else {
            return janet_wrap_array(janet_array(0));
        };
        let mut errors = Vec::new();
        collect_syntax_errors(tree.root_node(), &mut errors);
        errors_to_janet(&errors)
    })
}

unsafe extern "C-unwind" fn c_ts_syntax_errors_text(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(lang) = conv::get_str(argc, argv, 0) else {
            return janet_wrap_array(janet_array(0));
        };
        let Some(text) = conv::get_str(argc, argv, 1) else {
            return janet_wrap_array(janet_array(0));
        };
        let Some(tree) = parse_with_lang(&lang, &text) else {
            return janet_wrap_array(janet_array(0));
        };
        let mut errors = Vec::new();
        collect_syntax_errors(tree.root_node(), &mut errors);
        errors_to_janet(&errors)
    }
}

unsafe extern "C-unwind" fn c_ts_query_text(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(lang) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(text) = conv::get_str(argc, argv, 1) else {
            return conv::nil();
        };
        let Some(query) = conv::get_str(argc, argv, 2) else {
            return conv::nil();
        };
        let Some(captures) = ts_registry::run_query(&lang, &text, &query) else {
            return conv::nil();
        };
        let out = janet_array(captures.len() as i32);
        for (start, end, name) in captures {
            let entry = janet_array(3);
            janet_array_push(entry, conv::integer(start as i32));
            janet_array_push(entry, conv::integer(end as i32));
            janet_array_push(entry, conv::string(&name));
            janet_array_push(out, janet_wrap_array(entry));
        }
        janet_wrap_array(out)
    }
}

unsafe extern "C-unwind" fn c_ts_node_at(argc: i32, argv: *mut Janet) -> Janet {
    with_editor(|ed| unsafe {
        let Some(buf_id) = conv::get_int(argc, argv, 0).map(|n| n as usize) else {
            return conv::nil();
        };
        let offset = conv::get_int(argc, argv, 1).unwrap_or(0).max(0) as usize;
        let Some((text, tree)) = buffer_text_and_tree(ed, buf_id) else {
            return conv::nil();
        };
        let root = tree.root_node();
        let node = root
            .named_descendant_for_byte_range(offset, offset)
            .or_else(|| root.descendant_for_byte_range(offset, offset));
        let Some(node) = node else {
            return conv::nil();
        };
        let start = node.start_byte();
        let end = node.end_byte().min(text.len());
        let slice_end = text.floor_char_boundary(end.min(start + MAX_NODE_TEXT_BYTES));
        let node_text = text.get(start..slice_end).unwrap_or("");
        let sp = node.start_position();
        let ep = node.end_position();

        let tbl = janet_table(9);
        janet_table_put(tbl, conv::keyword("kind"), conv::string(node.kind()));
        janet_table_put(tbl, conv::keyword("start"), conv::integer(start as i32));
        janet_table_put(tbl, conv::keyword("end"), conv::integer(end as i32));
        janet_table_put(
            tbl,
            conv::keyword("start-line"),
            conv::integer((sp.row + 1) as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("start-col"),
            conv::integer(sp.column as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("end-line"),
            conv::integer((ep.row + 1) as i32),
        );
        janet_table_put(
            tbl,
            conv::keyword("end-col"),
            conv::integer(ep.column as i32),
        );
        janet_table_put(tbl, conv::keyword("text"), conv::string(node_text));
        if let Some(parent) = node.parent() {
            janet_table_put(
                tbl,
                conv::keyword("parent-kind"),
                conv::string(parent.kind()),
            );
        }
        janet_wrap_table(tbl)
    })
}

unsafe extern "C-unwind" fn c_ts_matches_text(argc: i32, argv: *mut Janet) -> Janet {
    unsafe {
        let Some(lang) = conv::get_str(argc, argv, 0) else {
            return conv::nil();
        };
        let Some(text) = conv::get_str(argc, argv, 1) else {
            return conv::nil();
        };
        let Some(query_src) = conv::get_str(argc, argv, 2) else {
            return conv::nil();
        };
        let Some(language) = ts_registry::with_language_map(|m| m.get(&lang).cloned()) else {
            return conv::nil();
        };
        let Ok(query) = tree_sitter::Query::new(&language, &query_src) else {
            return conv::nil();
        };
        let Some(mut parser) = ts_registry::new_parser_for(&language).ok() else {
            return conv::nil();
        };
        let Some(tree) = parser.parse(text.as_bytes(), None) else {
            return conv::nil();
        };

        let capture_names = query.capture_names();
        let mut cursor = tree_sitter::QueryCursor::new();
        let mut matches = cursor.matches(&query, tree.root_node(), text.as_bytes());
        let out = janet_array(16);
        while let Some(m) = matches.next() {
            let row = janet_table(m.captures().len() as i32);
            for cap in m.captures() {
                let Some(cname) = capture_names.get(cap.index as usize) else {
                    continue;
                };
                let node = cap.node;
                let start = node.start_byte();
                let end = node.end_byte().min(text.len());
                let slice_end = text.floor_char_boundary(end.min(start + MAX_MATCH_TEXT_BYTES));
                let slice = text.get(start..slice_end).unwrap_or("");
                let sp = node.start_position();

                let info = janet_table(5);
                janet_table_put(info, conv::keyword("start"), conv::integer(start as i32));
                janet_table_put(info, conv::keyword("end"), conv::integer(end as i32));
                janet_table_put(info, conv::keyword("line"), conv::integer((sp.row + 1) as i32));
                janet_table_put(info, conv::keyword("col"), conv::integer(sp.column as i32));
                janet_table_put(info, conv::keyword("text"), conv::string(slice));
                janet_table_put(row, conv::keyword(cname), janet_wrap_table(info));
            }
            janet_array_push(out, janet_wrap_table(row));
        }
        janet_wrap_array(out)
    }
}

pub fn register() -> Vec<JanetReg> {
    vec![
        JanetReg {
            name: c"ts/syntax-errors".as_ptr() as *const _,
            cfun: Some(c_ts_syntax_errors as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return tree-sitter syntax errors for a buffer as [[line col end-line end-col msg] ...]"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"ts/syntax-errors-text".as_ptr() as *const _,
            cfun: Some(
                c_ts_syntax_errors_text as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet,
            ),
            documentation: c"Parse text with a loaded grammar and return syntax errors as [[line col end-line end-col msg] ...]"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"ts/query-text".as_ptr() as *const _,
            cfun: Some(c_ts_query_text as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Parse text with a loaded grammar and run a tree-sitter query"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"ts/node-at".as_ptr() as *const _,
            cfun: Some(c_ts_node_at as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Return the tree-sitter AST node at a byte offset in a buffer"
                .as_ptr() as *const _,
        },
        JanetReg {
            name: c"ts/matches-text".as_ptr() as *const _,
            cfun: Some(c_ts_matches_text as unsafe extern "C-unwind" fn(i32, *mut Janet) -> Janet),
            documentation: c"Parse text with a loaded grammar and return structured match tables per query match"
                .as_ptr() as *const _,
        },
    ]
}
