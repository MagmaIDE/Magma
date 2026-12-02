//! Inline editor decorations for debugger variable values.
//!
//! When a debug session is paused at a source location, attaches `EndOfLine`
//! decorations in the `"debug-values"` layer showing current local (and watch)
//! values on lines that reference them.

use std::collections::{HashMap, HashSet};

use super::SessionId;
use super::types::Variable;
use crate::state::Editor;

pub const LAYER: &str = "debug-values";

const SCAN_LINES_ABOVE: usize = 50;
const MAX_VALUE_CHARS: usize = 48;
const MAX_LINE_CHARS: usize = 88;
const MAX_SUMMARY_ITEMS: usize = 4;

/// True when `v` has children and its raw DAP `value` is empty, a bare hex
/// memory address, or an opaque placeholder — worth expanding 1 level to
/// synthesize a JetBrains-style inline summary.
pub fn needs_summary(v: &Variable) -> bool {
    if v.variables_reference <= 0 {
        return false;
    }
    let val = v.value.trim();
    val.is_empty()
        || is_hex_address(val)
        || matches!(val, "{...}" | "(...)" | "..." | "struct" | "Object")
}

/// Format a variable's display value, synthesizing a compact JetBrains-style
/// summary (`{ field: val, … }` / `[v0, v1, …]` / dereferenced pointer) from
/// fetched children when the raw DAP value is only an address or placeholder.
pub fn format_var_value(v: &Variable, scopes: &HashMap<i64, Vec<Variable>>) -> String {
    format_var_value_depth(v, scopes, 0)
}

fn format_var_value_depth(v: &Variable, scopes: &HashMap<i64, Vec<Variable>>, depth: u8) -> String {
    if !needs_summary(v) || depth >= 2 {
        return v.value.clone();
    }
    let Some(children) = scopes.get(&v.variables_reference) else {
        return v.value.clone();
    };
    if children.is_empty() {
        return v.value.clone();
    }
    // Single deref child (e.g. `*x` on a Rust `&T` / pointer in LLDB).
    if children.len() == 1 && children[0].name.starts_with('*') {
        let inner = format_var_value_depth(&children[0], scopes, depth + 1);
        if !inner.is_empty() && !is_hex_address(inner.trim()) {
            return inner;
        }
    }
    let indexed = children.iter().all(|c| {
        (c.name.starts_with('[') && c.name.ends_with(']'))
            || c.name.chars().all(|ch| ch.is_ascii_digit())
    });
    let mut parts: Vec<String> = Vec::new();
    for child in children.iter().take(MAX_SUMMARY_ITEMS) {
        let child_val = format_var_value_depth(child, scopes, depth + 1);
        let short = sanitize_and_truncate(&child_val, 24);
        if short.is_empty() {
            continue;
        }
        if indexed {
            parts.push(short);
        } else {
            parts.push(format!("{}: {short}", child.name));
        }
    }
    if parts.is_empty() {
        return v.value.clone();
    }
    let ellipsis = if children.len() > MAX_SUMMARY_ITEMS {
        ", …"
    } else {
        ""
    };
    if indexed {
        format!("[{}{ellipsis}]", parts.join(", "))
    } else {
        format!("{{ {}{ellipsis} }}", parts.join(", "))
    }
}

fn is_hex_address(s: &str) -> bool {
    let head = s.split_whitespace().next().unwrap_or(s);
    let Some(rest) = head.strip_prefix("0x").or_else(|| head.strip_prefix("0X")) else {
        return false;
    };
    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_hexdigit())
}

/// Remove all inline debug value decorations across every open buffer view.
pub fn clear(ed: &mut Editor) {
    let mut changed = false;
    for view in ed.views.values_mut() {
        if view.decoration_layers.contains_key(LAYER) {
            view.decor_clear_layer(LAYER);
            changed = true;
        }
    }
    if changed {
        ed.frame_dirty = true;
    }
}

/// Recompute inline variable decorations for `session_id`'s inspected frame.
pub fn sync(ed: &mut Editor, session_id: SessionId) {
    clear(ed);

    let Some(session) = ed.debug.sessions.get(&session_id) else {
        return;
    };
    if !session.stopped {
        return;
    }
    let Some(frame) = session.current_frame() else {
        return;
    };
    let Some(path) = frame.source.as_deref() else {
        return;
    };
    if frame.line == 0 {
        return;
    }

    let mut vars: HashMap<String, String> = HashMap::new();
    if let Some(r) = session.scope_ref
        && let Some(scope_vars) = session.variable_scopes.get(&r)
    {
        for v in scope_vars {
            let formatted = format_var_value(v, &session.variable_scopes);
            if is_displayable_var(&v.name, &formatted) {
                vars.entry(v.name.clone()).or_insert(formatted);
            }
        }
    }
    for (expr, res) in ed.debug.watches.iter().zip(session.watch_results.iter()) {
        if let Some(val) = res.as_deref()
            && !val.starts_with('!')
            && is_identifier(expr)
            && is_displayable_var(expr, val)
        {
            vars.entry(expr.clone()).or_insert_with(|| val.to_string());
        }
    }
    if vars.is_empty() {
        return;
    }

    let Some((key, arc)) = ed
        .buffers
        .iter()
        .find(|(_, a)| a.lock().unwrap_or_else(|e| e.into_inner()).path.as_deref() == Some(path))
        .map(|(k, a)| (k, a.clone()))
    else {
        return;
    };

    let stop_line = frame.line.saturating_sub(1);
    let start_line = stop_line.saturating_sub(SCAN_LINES_ABOVE);

    let annotations: Vec<(usize, String)> = {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        let max_line = stop_line.min(buf.line_count().saturating_sub(1));
        (start_line..=max_line)
            .filter_map(|line_idx| {
                let text = buf.line(line_idx)?;
                let formatted = format_line_values(&text, &vars)?;
                Some((line_idx, formatted))
            })
            .collect()
    };

    if annotations.is_empty() {
        return;
    }
    if let Some(view) = ed.views.get_mut(&key) {
        for (line_idx, text) in annotations {
            view.decor_set_eol(LAYER, line_idx, text, "comment-face".to_string());
        }
        ed.frame_dirty = true;
    }
}

fn is_displayable_var(name: &str, value: &str) -> bool {
    !name.is_empty() && !value.is_empty() && !name.starts_with('$') && !name.starts_with('(')
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn format_line_values(line: &str, vars: &HashMap<String, String>) -> Option<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut parts: Vec<String> = Vec::new();

    for ident in extract_identifiers(line) {
        if !seen.insert(ident) {
            continue;
        }
        if let Some(raw_val) = vars.get(ident) {
            let val = sanitize_and_truncate(raw_val, MAX_VALUE_CHARS);
            if !val.is_empty() {
                parts.push(format!("{ident} = {val}"));
            }
        }
    }

    if parts.is_empty() {
        return None;
    }
    let joined = parts.join(", ");
    let clipped = if joined.chars().count() > MAX_LINE_CHARS {
        let mut s: String = joined.chars().take(MAX_LINE_CHARS - 1).collect();
        s.push('…');
        s
    } else {
        joined
    };
    Some(format!("  {clipped}"))
}

fn extract_identifiers(line: &str) -> impl Iterator<Item = &str> {
    let bytes = line.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < bytes.len() {
            let b = bytes[i];
            if b.is_ascii_alphabetic() || b == b'_' {
                let start = i;
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                return Some(&line[start..i]);
            }
            i += 1;
        }
        None
    })
}

fn sanitize_and_truncate(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut count = 0;
    for c in raw.chars() {
        let ch = if c == '\n' || c == '\r' || c == '\t' {
            ' '
        } else if c.is_control() {
            continue;
        } else {
            c
        };
        if count >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
        count += 1;
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debug::types::{StackFrame, Variable};

    #[test]
    fn format_line_values_matches_identifiers_in_order_and_dedups() {
        let mut vars = HashMap::new();
        vars.insert("x".into(), "42".into());
        vars.insert("total".into(), "100".into());
        assert_eq!(
            format_line_values("    let total = x + x;", &vars).as_deref(),
            Some("  total = 100, x = 42")
        );
        assert_eq!(format_line_values("    println!(\"hi\");", &vars), None);
    }

    #[test]
    fn sync_attaches_and_clear_removes_debug_value_decorations() {
        let mut ed = Editor::new(Box::new(crate::storage::disk::DiskFileSystem::new()));
        let key = ed.create_buffer_from_str(
            "main.rs",
            "fn main() {\n    let x = 7;\n    let y = x + 1;\n}\n",
        );
        {
            let arc = ed.buffers.get(key).unwrap();
            arc.lock().unwrap().path = Some("/proj/main.rs".into());
        }
        let sid = ed.debug.new_session("lldb-dap".into());
        {
            let s = ed.debug.sessions.get_mut(&sid).unwrap();
            s.stopped = true;
            s.set_frames(vec![StackFrame {
                id: 1,
                name: "main".into(),
                source: Some("/proj/main.rs".into()),
                line: 3,
                column: 1,
            }]);
            s.scope_ref = Some(10);
            s.set_variables(
                10,
                vec![
                    Variable {
                        name: "x".into(),
                        value: "7".into(),
                        type_name: Some("i32".into()),
                        variables_reference: 0,
                    },
                    Variable {
                        name: "y".into(),
                        value: "8".into(),
                        type_name: Some("i32".into()),
                        variables_reference: 0,
                    },
                ],
            );
        }

        sync(&mut ed, sid);
        let layer = ed
            .views
            .get(&key)
            .unwrap()
            .decoration_layers
            .get(LAYER)
            .unwrap();
        assert_eq!(layer.len(), 2);

        clear(&mut ed);
        assert!(
            !ed.views
                .get(&key)
                .unwrap()
                .decoration_layers
                .contains_key(LAYER)
        );
    }

    #[test]
    fn format_var_value_synthesizes_struct_array_and_deref_summaries() {
        let mut scopes = HashMap::new();
        scopes.insert(
            20,
            vec![
                Variable {
                    name: "x".into(),
                    value: "10".into(),
                    type_name: Some("i32".into()),
                    variables_reference: 0,
                },
                Variable {
                    name: "y".into(),
                    value: "20".into(),
                    type_name: Some("i32".into()),
                    variables_reference: 0,
                },
            ],
        );
        scopes.insert(
            21,
            vec![Variable {
                name: "*p".into(),
                value: "0x16fdff100".into(),
                type_name: Some("Point".into()),
                variables_reference: 20,
            }],
        );
        scopes.insert(
            22,
            vec![
                Variable {
                    name: "[0]".into(),
                    value: "1".into(),
                    type_name: None,
                    variables_reference: 0,
                },
                Variable {
                    name: "[1]".into(),
                    value: "2".into(),
                    type_name: None,
                    variables_reference: 0,
                },
            ],
        );

        let pt = Variable {
            name: "pt".into(),
            value: "0x000000016fdff100".into(),
            type_name: Some("Point".into()),
            variables_reference: 20,
        };
        assert_eq!(format_var_value(&pt, &scopes), "{ x: 10, y: 20 }");

        let ptr = Variable {
            name: "p".into(),
            value: "0x000000016fdff100".into(),
            type_name: Some("&Point".into()),
            variables_reference: 21,
        };
        assert_eq!(format_var_value(&ptr, &scopes), "{ x: 10, y: 20 }");

        let arr = Variable {
            name: "nums".into(),
            value: "".into(),
            type_name: Some("[i32; 2]".into()),
            variables_reference: 22,
        };
        assert_eq!(format_var_value(&arr, &scopes), "[1, 2]");
    }
}
