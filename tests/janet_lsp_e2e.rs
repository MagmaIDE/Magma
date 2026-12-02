#![cfg(feature = "janet")]

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use semantic::lsp::{Event, EventSink, LspHandle, ServerState};
use serde_json::json;

struct ChannelSink(mpsc::Sender<Event>);

impl EventSink for ChannelSink {
    fn send(&self, event: Event) {
        let _ = self.0.send(event);
    }
}

fn recv_matching<F, T>(rx: &mpsc::Receiver<Event>, timeout: Duration, mut pred: F) -> T
where
    F: FnMut(Event) -> Option<T>,
{
    let deadline = Instant::now() + timeout;
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        let ev = rx
            .recv_timeout(rem)
            .expect("timed out waiting for expected LSP event");
        if let Some(val) = pred(ev) {
            return val;
        }
    }
}

#[test]
fn janet_lsp_e2e_lifecycle_diagnostics_hover_definition_symbols_and_completion() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let script = repo_root.join("plugins/janet/jlsp/main.janet");
    let magma_exe = env!("CARGO_BIN_EXE_magma");

    let (tx, rx) = mpsc::channel();
    let handle = LspHandle::start(
        magma_exe,
        &["--janet".into(), script.to_string_lossy().into_owned()],
        "janet",
        Some(repo_root.to_string_lossy().into_owned()),
        None,
        ChannelSink(tx),
    )
    .expect("janet-lsp failed to start or initialize");
    assert_eq!(handle.state(), ServerState::Ready);

    let uri = format!(
        "file://{}/plugins/janet/sample_test.janet",
        repo_root.to_string_lossy()
    );

    // 1. Broken buffer produces a syntax diagnostic.
    handle.did_open(&uri, "(defn broken [x] (+ x 1", 1);
    let diags = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::Diagnostics { diagnostics, .. } if !diagnostics.is_empty() => Some(diagnostics),
        _ => None,
    });
    assert!(
        diags[0].message.contains("unclosed"),
        "expected unclosed delimiter diagnostic, got: {:?}",
        diags
    );

    // 2. Valid buffer with cross-file import, local bindings, stdlib & Magma API.
    let src = "(import ./jlsp/json :as j)\n(defn greet \"Say hello\" [name]\n  (let [msg (j/encode name)]\n    (buffer/current)\n    (map string [msg])))\n(greet \"world\")\n";
    handle.did_change(&uri, src, 2);
    recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::Diagnostics { diagnostics, .. } if diagnostics.is_empty() => Some(()),
        _ => None,
    });

    // Hover on Magma API symbol `buffer/current` (line 3, col 6).
    handle.request(
        "textDocument/hover",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 3, "character": 6 } }),
        0,
        2,
    );
    let hover = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::Hover { contents, .. } => Some(contents),
        _ => None,
    });
    assert!(
        hover.contains("buffer/current"),
        "expected Magma API hover for buffer/current, got: {hover}"
    );

    // Go-to-definition from `(greet "world")` (line 5, col 2) -> `(defn greet ...)` (line 1).
    handle.request(
        "textDocument/definition",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 5, "character": 2 } }),
        0,
        2,
    );
    let def_line = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::Definition { start_line, .. } => Some(start_line),
        _ => None,
    });
    assert_eq!(def_line, 1);

    // Cross-file go-to-definition from `(j/encode name)` (line 2, col 14) -> plugins/janet/lsp/json.janet.
    handle.request(
        "textDocument/definition",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 2, "character": 14 } }),
        0,
        2,
    );
    let cross_uri = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::Definition { uri, .. } => Some(uri),
        _ => None,
    });
    assert!(
        cross_uri.ends_with("plugins/janet/jlsp/json.janet"),
        "expected cross-file jump to json.janet, got: {cross_uri}"
    );

    // References for `greet` (declaration on line 1 + call on line 5).
    handle.request(
        "textDocument/references",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": 5, "character": 2 },
            "context": { "includeDeclaration": true }
        }),
        0,
        2,
    );
    let refs = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::References { locations, .. } => Some(locations),
        _ => None,
    });
    assert!(
        refs.len() >= 2,
        "expected >=2 references to greet, got: {refs:?}"
    );

    // Signature help inside `(greet "world")` (line 5, col 9).
    handle.request(
        "textDocument/signatureHelp",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 5, "character": 9 } }),
        0,
        2,
    );
    let sig_json = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::SignatureHelp { json, .. } => Some(json),
        _ => None,
    });
    assert!(
        sig_json.contains("(greet name)"),
        "expected signature help for greet, got: {sig_json}"
    );

    // Document symbols include `greet`.
    handle.request(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri } }),
        0,
        2,
    );
    let syms = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::DocumentSymbols { symbols, .. } => Some(symbols),
        _ => None,
    });
    assert!(syms.iter().any(|s| s.name == "greet"), "got: {syms:?}");

    // Completion at `buffer/` prefix returns Magma API completions.
    handle.request(
        "textDocument/completion",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 3, "character": 12 } }),
        0,
        2,
    );
    let items = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::CompletionItems { items, .. } => Some(items),
        _ => None,
    });
    assert!(
        items.contains("buffer/current"),
        "expected buffer/current in completions, got: {items}"
    );

    // 3. Unused local and undefined symbol produce static diagnostics.
    handle.did_change(&uri, "(defn f [x] (let [unused 1] (no-such-fn x)))", 3);
    let static_diags = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::Diagnostics { diagnostics, .. } if diagnostics.len() >= 2 => Some(diagnostics),
        _ => None,
    });
    assert!(
        static_diags
            .iter()
            .any(|d| d.message.contains("unused local")),
        "expected unused local diagnostic, got: {static_diags:?}"
    );
    assert!(
        static_diags
            .iter()
            .any(|d| d.message.contains("undefined symbol")),
        "expected undefined symbol diagnostic, got: {static_diags:?}"
    );

    // 4. Semantic tokens on the buffer return decoded tokens.
    handle.request(
        "textDocument/semanticTokens/full",
        json!({ "textDocument": { "uri": uri } }),
        0,
        3,
    );
    let tokens = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::SemanticTokens { tokens, .. } => Some(tokens),
        _ => None,
    });
    assert!(!tokens.is_empty(), "expected semantic tokens");

    // 5. Rename `x` -> `val` updates both parameter declaration and reference.
    handle.request(
        "textDocument/rename",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": 0, "character": 9 },
            "newName": "val"
        }),
        0,
        3,
    );
    let rename_edit = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::RenameResult { edit, .. } => Some(edit),
        _ => None,
    });
    assert!(
        rename_edit.contains("\"newText\":\"val\""),
        "expected rename edits for val, got: {rename_edit}"
    );

    // 6. Code action offers quick-fix to prefix `unused` with `_`.
    handle.request(
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": uri },
            "range": { "start": { "line": 0, "character": 18 }, "end": { "line": 0, "character": 24 } },
            "context": {
                "diagnostics": [{
                    "range": { "start": { "line": 0, "character": 18 }, "end": { "line": 0, "character": 24 } },
                    "severity": 4,
                    "message": "unused local 'unused'"
                }]
            }
        }),
        0,
        3,
    );
    let actions = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::CodeActions { actions, .. } => Some(actions),
        _ => None,
    });
    assert!(
        actions.contains("Prefix 'unused' with '_'"),
        "expected unused quick-fix action, got: {actions}"
    );

    // 7. Formatting re-indents misaligned multi-line Janet source.
    handle.did_change(&uri, "(defn f [x]\n(+ x 1))\n", 4);
    handle.request(
        "textDocument/formatting",
        json!({ "textDocument": { "uri": uri }, "options": { "tabSize": 2, "insertSpaces": true } }),
        0,
        4,
    );
    let fmt_resp = recv_matching(&rx, Duration::from_secs(5), |ev| match ev {
        Event::Response { method, result, .. } if method == "textDocument/formatting" => {
            Some(result)
        }
        _ => None,
    });
    assert!(
        fmt_resp.contains("  (+ x 1))"),
        "expected formatted indentation edit, got: {fmt_resp}"
    );

    handle.shutdown();
}
