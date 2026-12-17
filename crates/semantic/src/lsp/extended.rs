//! Extended LSP requests & parsers: incremental `didChange`, call/type
//! hierarchy, code lens, document highlight, selection range, linked editing,
//! pull diagnostics, and `workspace/executeCommand`.

use serde_json::{Value, json};

use super::LspHandle;
use super::incremental::compute_incremental_change;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentHighlight {
    pub start_line: u32,
    pub start_char: u32,
    pub end_line: u32,
    pub end_char: u32,
    /// 1 = Text, 2 = Read, 3 = Write.
    pub kind: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLensItem {
    pub line: u32,
    pub title: String,
    pub command: String,
    pub arguments: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HierarchyItem {
    pub name: String,
    pub kind: u32,
    pub uri: String,
    pub line: u32,
    pub character: u32,
    pub raw: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRange {
    pub start_line: u32,
    pub start_char: u32,
    pub end_line: u32,
    pub end_char: u32,
}

impl LspHandle {
    /// Send `textDocument/didChange` incrementally when the server negotiated
    /// incremental sync (`textDocumentSync.change == 2`), falling back to
    /// full-text sync otherwise.
    pub fn did_change_incremental(&self, uri: &str, old_text: &str, new_text: &str, version: u64) {
        if self.sync_kind() == Some(2)
            && let Some(change) = compute_incremental_change(old_text, new_text)
        {
            self.notify(
                "textDocument/didChange",
                json!({
                    "textDocument": { "uri": uri, "version": version },
                    "contentChanges": [{
                        "range": {
                            "start": { "line": change.start_line, "character": change.start_char },
                            "end": { "line": change.end_line, "character": change.end_char }
                        },
                        "text": change.text
                    }]
                }),
            );
            return;
        }
        self.did_change(uri, new_text, version);
    }

    pub fn prepare_call_hierarchy(
        &self,
        uri: &str,
        line: u32,
        character: u32,
        buf_key: usize,
        revision: u64,
    ) -> u64 {
        self.request(
            "textDocument/prepareCallHierarchy",
            pos_params(uri, line, character),
            buf_key,
            revision,
        )
    }

    pub fn call_hierarchy_incoming(&self, item: Value, buf_key: usize, revision: u64) -> u64 {
        self.request(
            "callHierarchy/incomingCalls",
            json!({ "item": item }),
            buf_key,
            revision,
        )
    }

    pub fn call_hierarchy_outgoing(&self, item: Value, buf_key: usize, revision: u64) -> u64 {
        self.request(
            "callHierarchy/outgoingCalls",
            json!({ "item": item }),
            buf_key,
            revision,
        )
    }

    pub fn prepare_type_hierarchy(
        &self,
        uri: &str,
        line: u32,
        character: u32,
        buf_key: usize,
        revision: u64,
    ) -> u64 {
        self.request(
            "textDocument/prepareTypeHierarchy",
            pos_params(uri, line, character),
            buf_key,
            revision,
        )
    }

    pub fn type_hierarchy_supertypes(&self, item: Value, buf_key: usize, revision: u64) -> u64 {
        self.request(
            "typeHierarchy/supertypes",
            json!({ "item": item }),
            buf_key,
            revision,
        )
    }

    pub fn type_hierarchy_subtypes(&self, item: Value, buf_key: usize, revision: u64) -> u64 {
        self.request(
            "typeHierarchy/subtypes",
            json!({ "item": item }),
            buf_key,
            revision,
        )
    }

    pub fn code_lens(&self, uri: &str, buf_key: usize, revision: u64) -> u64 {
        self.request(
            "textDocument/codeLens",
            json!({ "textDocument": { "uri": uri } }),
            buf_key,
            revision,
        )
    }

    pub fn document_highlight(
        &self,
        uri: &str,
        line: u32,
        character: u32,
        buf_key: usize,
        revision: u64,
    ) -> u64 {
        self.request(
            "textDocument/documentHighlight",
            pos_params(uri, line, character),
            buf_key,
            revision,
        )
    }

    pub fn selection_range(
        &self,
        uri: &str,
        positions: &[(u32, u32)],
        buf_key: usize,
        revision: u64,
    ) -> u64 {
        let pos_json: Vec<Value> = positions
            .iter()
            .map(|(l, c)| json!({ "line": l, "character": c }))
            .collect();
        self.request(
            "textDocument/selectionRange",
            json!({ "textDocument": { "uri": uri }, "positions": pos_json }),
            buf_key,
            revision,
        )
    }

    pub fn linked_editing_range(
        &self,
        uri: &str,
        line: u32,
        character: u32,
        buf_key: usize,
        revision: u64,
    ) -> u64 {
        self.request(
            "textDocument/linkedEditingRange",
            pos_params(uri, line, character),
            buf_key,
            revision,
        )
    }

    pub fn pull_diagnostics(&self, uri: &str, buf_key: usize, revision: u64) -> u64 {
        self.request(
            "textDocument/diagnostic",
            json!({ "textDocument": { "uri": uri } }),
            buf_key,
            revision,
        )
    }

    pub fn execute_command(&self, command: &str, arguments: Vec<Value>) -> u64 {
        self.request_workspace(
            "workspace/executeCommand",
            json!({ "command": command, "arguments": arguments }),
        )
    }
}

fn pos_params(uri: &str, line: u32, character: u32) -> Value {
    json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": character }
    })
}

fn parse_range(v: &Value) -> Option<TextRange> {
    let s = v.get("start")?;
    let e = v.get("end")?;
    Some(TextRange {
        start_line: s.get("line")?.as_u64()? as u32,
        start_char: s.get("character")?.as_u64()? as u32,
        end_line: e.get("line")?.as_u64()? as u32,
        end_char: e.get("character")?.as_u64()? as u32,
    })
}

pub fn parse_document_highlights(val: &Value) -> Vec<DocumentHighlight> {
    val.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let r = parse_range(item.get("range")?)?;
                    let kind = item.get("kind").and_then(Value::as_u64).unwrap_or(1) as u8;
                    Some(DocumentHighlight {
                        start_line: r.start_line,
                        start_char: r.start_char,
                        end_line: r.end_line,
                        end_char: r.end_char,
                        kind,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_code_lenses(val: &Value) -> Vec<CodeLensItem> {
    val.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let line = item
                        .get("range")?
                        .get("start")?
                        .get("line")?
                        .as_u64()? as u32;
                    let cmd = item.get("command")?;
                    let title = cmd.get("title")?.as_str()?.to_string();
                    let command = cmd.get("command")?.as_str()?.to_string();
                    let arguments = cmd
                        .get("arguments")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    Some(CodeLensItem {
                        line,
                        title,
                        command,
                        arguments,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_selection_ranges(val: &Value) -> Vec<TextRange> {
    let mut out = Vec::new();
    let Some(first) = val.as_array().and_then(|a| a.first()) else {
        return out;
    };
    let mut cur = Some(first);
    while let Some(node) = cur {
        if let Some(r) = node.get("range").and_then(parse_range) {
            out.push(r);
        }
        cur = node.get("parent");
    }
    out
}

pub fn parse_linked_editing_ranges(val: &Value) -> Vec<TextRange> {
    val.get("ranges")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(parse_range).collect())
        .unwrap_or_default()
}

pub fn parse_hierarchy_items(val: &Value) -> Vec<HierarchyItem> {
    val.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    let kind = item.get("kind").and_then(Value::as_u64).unwrap_or(0) as u32;
                    let uri = item.get("uri")?.as_str()?.to_string();
                    let r = item
                        .get("selectionRange")
                        .or_else(|| item.get("range"))
                        .and_then(parse_range)?;
                    Some(HierarchyItem {
                        name,
                        kind,
                        uri,
                        line: r.start_line,
                        character: r.start_char,
                        raw: item.clone(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsers_decode_all_extended_lsp_responses() {
        let hl = parse_document_highlights(&json!([
            { "range": { "start": { "line": 1, "character": 2 }, "end": { "line": 1, "character": 5 } }, "kind": 3 }
        ]));
        assert_eq!(hl.len(), 1);
        assert_eq!(hl[0].kind, 3);

        let lenses = parse_code_lenses(&json!([
            { "range": { "start": { "line": 4, "character": 0 }, "end": { "line": 4, "character": 10 } },
              "command": { "title": "Run Test", "command": "rust-analyzer.runSingle", "arguments": [1] } }
        ]));
        assert_eq!(lenses.len(), 1);
        assert_eq!(lenses[0].title, "Run Test");
        assert_eq!(lenses[0].command, "rust-analyzer.runSingle");

        let sel = parse_selection_ranges(&json!([
            { "range": { "start": { "line": 2, "character": 4 }, "end": { "line": 2, "character": 8 } },
              "parent": { "range": { "start": { "line": 2, "character": 0 }, "end": { "line": 2, "character": 20 } } } }
        ]));
        assert_eq!(sel.len(), 2);
        assert_eq!(sel[1].end_char, 20);

        let linked = parse_linked_editing_ranges(&json!({
            "ranges": [
                { "start": { "line": 0, "character": 1 }, "end": { "line": 0, "character": 4 } },
                { "start": { "line": 0, "character": 10 }, "end": { "line": 0, "character": 13 } }
            ]
        }));
        assert_eq!(linked.len(), 2);

        let hier = parse_hierarchy_items(&json!([
            { "name": "foo", "kind": 12, "uri": "file:///a.rs",
              "range": { "start": { "line": 5, "character": 0 }, "end": { "line": 8, "character": 1 } },
              "selectionRange": { "start": { "line": 5, "character": 3 }, "end": { "line": 5, "character": 6 } } }
        ]));
        assert_eq!(hier.len(), 1);
        assert_eq!(hier[0].name, "foo");
        assert_eq!(hier[0].character, 3);
    }
}
