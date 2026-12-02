//! Parser for `textDocument/documentSymbol` responses.
//!
//! Supports both hierarchical `DocumentSymbol[]` (flattened with depth) and
//! flat `SymbolInformation[]` responses.

use serde_json::Value;

use super::event::DocumentSymbolItem;

fn symbol_kind_label(kind: u64) -> &'static str {
    match kind {
        1 => "file",
        2 => "module",
        3 => "namespace",
        4 => "package",
        5 => "class",
        6 => "method",
        7 => "property",
        8 => "field",
        9 => "ctor",
        10 => "enum",
        11 => "interface",
        12 => "fn",
        13 => "var",
        14 => "const",
        15 => "string",
        16 => "number",
        17 => "bool",
        18 => "array",
        19 => "object",
        20 => "key",
        21 => "null",
        22 => "variant",
        23 => "struct",
        24 => "event",
        25 => "op",
        26 => "type",
        _ => "sym",
    }
}

fn push_doc_symbol(val: &Value, depth: usize, out: &mut Vec<DocumentSymbolItem>) {
    let Some(name) = val.get("name").and_then(Value::as_str) else {
        return;
    };
    let kind = symbol_kind_label(val.get("kind").and_then(Value::as_u64).unwrap_or(0)).to_string();
    let detail = val
        .get("detail")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    // Hierarchical DocumentSymbol has selectionRange/range; flat SymbolInformation has location.range.
    let full_range = val
        .get("range")
        .or_else(|| val.get("location").and_then(|l| l.get("range")));
    let start = val
        .get("selectionRange")
        .or(full_range)
        .and_then(|r| r.get("start"));

    let line = start
        .and_then(|s| s.get("line"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let column = start
        .and_then(|s| s.get("character"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let end_line = full_range
        .and_then(|r| r.get("end"))
        .and_then(|e| e.get("line"))
        .and_then(Value::as_u64)
        .map(|v| v as usize);

    out.push(DocumentSymbolItem {
        name: name.to_string(),
        kind,
        detail,
        line,
        column,
        end_line,
        depth,
    });

    if let Some(children) = val.get("children").and_then(Value::as_array) {
        for child in children {
            push_doc_symbol(child, depth + 1, out);
        }
    }
}

/// Parse a `textDocument/documentSymbol` result JSON into a flattened list.
/// Supports both hierarchical `DocumentSymbol[]` (via `children`) and flat
/// `SymbolInformation[]` (reconstructing nesting from `containerName`).
pub fn parse_document_symbols(result: &Value) -> Vec<DocumentSymbolItem> {
    let Some(arr) = result.as_array() else {
        return Vec::new();
    };
    let has_children = arr.iter().any(|v| {
        v.get("children")
            .and_then(Value::as_array)
            .is_some_and(|c| !c.is_empty())
    });
    let has_containers = !has_children
        && arr.iter().any(|v| {
            v.get("containerName")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
        });

    if !has_containers {
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
            push_doc_symbol(item, 0, &mut out);
        }
        return out;
    }

    // Flat SymbolInformation[]: group children under their matching containerName.
    let mut flat: Vec<(DocumentSymbolItem, String)> = Vec::with_capacity(arr.len());
    for item in arr {
        let mut tmp = Vec::with_capacity(1);
        push_doc_symbol(item, 0, &mut tmp);
        if let Some(sym) = tmp.pop() {
            let container = item
                .get("containerName")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            flat.push((sym, container));
        }
    }

    let mut children_of: std::collections::HashMap<usize, Vec<usize>> =
        std::collections::HashMap::new();
    let mut roots: Vec<usize> = Vec::new();
    for i in 0..flat.len() {
        let container = &flat[i].1;
        let parent = if !container.is_empty() {
            (0..flat.len()).find(|&j| j != i && flat[j].0.name == *container)
        } else {
            None
        };
        if let Some(p) = parent {
            children_of.entry(p).or_default().push(i);
        } else {
            roots.push(i);
        }
    }

    fn emit(
        idx: usize,
        depth: usize,
        flat: &[(DocumentSymbolItem, String)],
        children_of: &std::collections::HashMap<usize, Vec<usize>>,
        visited: &mut [bool],
        out: &mut Vec<DocumentSymbolItem>,
    ) {
        if visited[idx] {
            return;
        }
        visited[idx] = true;
        let mut sym = flat[idx].0.clone();
        sym.depth = depth;
        out.push(sym);
        if let Some(kids) = children_of.get(&idx) {
            for &k in kids {
                emit(k, depth + 1, flat, children_of, visited, out);
            }
        }
    }

    let mut visited = vec![false; flat.len()];
    let mut out = Vec::with_capacity(flat.len());
    for r in roots {
        emit(r, 0, &flat, &children_of, &mut visited, &mut out);
    }
    for i in 0..flat.len() {
        if !visited[i] {
            emit(i, 0, &flat, &children_of, &mut visited, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_hierarchical_document_symbols() {
        let payload = json!([
            {
                "name": "Editor",
                "kind": 23,
                "selectionRange": { "start": { "line": 10, "character": 11 }, "end": { "line": 10, "character": 17 } },
                "children": [
                    {
                        "name": "open",
                        "kind": 6,
                        "detail": "(&mut self)",
                        "selectionRange": { "start": { "line": 15, "character": 8 }, "end": { "line": 15, "character": 12 } }
                    }
                ]
            }
        ]);
        let syms = parse_document_symbols(&payload);
        assert_eq!(syms.len(), 2);
        assert_eq!(syms[0].name, "Editor");
        assert_eq!(syms[0].kind, "struct");
        assert_eq!(syms[0].depth, 0);
        assert_eq!(syms[0].line, 10);
        assert_eq!(syms[1].name, "open");
        assert_eq!(syms[1].kind, "method");
        assert_eq!(syms[1].depth, 1);
        assert_eq!(syms[1].line, 15);
    }

    #[test]
    fn parses_flat_symbol_information() {
        let payload = json!([
            {
                "name": "main",
                "kind": 12,
                "location": { "uri": "file:///a.rs", "range": { "start": { "line": 2, "character": 3 }, "end": { "line": 2, "character": 7 } } }
            }
        ]);
        let syms = parse_document_symbols(&payload);
        assert_eq!(syms.len(), 1);
        assert_eq!(syms[0].name, "main");
        assert_eq!(syms[0].kind, "fn");
        assert_eq!(syms[0].line, 2);
        assert_eq!(syms[0].column, 3);
    }

    #[test]
    fn nests_flat_symbol_information_by_container_name() {
        let payload = json!([
            {
                "name": "Editor",
                "kind": 23,
                "location": { "uri": "file:///a.rs", "range": { "start": { "line": 1, "character": 0 } } }
            },
            {
                "name": "open",
                "kind": 6,
                "containerName": "Editor",
                "location": { "uri": "file:///a.rs", "range": { "start": { "line": 5, "character": 4 } } }
            }
        ]);
        let syms = parse_document_symbols(&payload);
        assert_eq!(syms.len(), 2);
        assert_eq!(syms[0].name, "Editor");
        assert_eq!(syms[0].depth, 0);
        assert_eq!(syms[1].name, "open");
        assert_eq!(syms[1].depth, 1);
    }
}
