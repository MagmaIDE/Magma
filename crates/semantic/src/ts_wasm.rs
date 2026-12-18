//! Portable WebAssembly Tree-sitter grammar loader (`.wasm`).
//!
//! One `.wasm` grammar file runs identically on macOS, Linux, Windows, ARM64,
//! and x86_64 without a local C compiler or platform-specific shared libraries.

use std::path::Path;
use std::sync::{LazyLock, Mutex};

use tree_sitter::{Language, Parser, WasmStore, wasmtime};

static WASM_ENGINE: LazyLock<wasmtime::Engine> = LazyLock::new(wasmtime::Engine::default);

/// Store that owns loaded WASM language definitions for the lifetime of the process.
static WASM_LOADER_STORE: LazyLock<Mutex<Option<WasmStore>>> = LazyLock::new(|| Mutex::new(None));

/// Create a `Parser` configured for `language`, attaching a fresh `WasmStore`
/// from the shared engine whenever `language.is_wasm()` is true.
pub fn new_parser_for(language: &Language) -> Result<Parser, String> {
    let mut parser = Parser::new();
    if language.is_wasm() {
        let store = WasmStore::new(&WASM_ENGINE)
            .map_err(|e| format!("cannot create tree-sitter wasm store: {e}"))?;
        parser
            .set_wasm_store(store)
            .map_err(|e| format!("cannot attach tree-sitter wasm store: {e}"))?;
    }
    parser
        .set_language(language)
        .map_err(|e| format!("grammar ABI incompatible with this tree-sitter runtime: {e}"))?;
    Ok(parser)
}

/// Load and ABI-validate a `.wasm` Tree-sitter grammar from raw bytes.
pub fn load_grammar_from_wasm_bytes(
    bytes: &[u8],
    lang_name: &str,
    symbol: Option<&str>,
) -> Result<Language, String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(s) = symbol {
        let trimmed = s.strip_prefix("tree_sitter_").unwrap_or(s);
        candidates.push(trimmed.to_string());
    }
    let normalized = lang_name.replace('-', "_");
    if !candidates.contains(&normalized) {
        candidates.push(normalized);
    }
    if let Ok(module) = wasmtime::Module::new(&WASM_ENGINE, bytes) {
        for exp in module.exports() {
            if let Some(name) = exp.name().strip_prefix("tree_sitter_")
                && !candidates.iter().any(|c| c == name)
            {
                candidates.push(name.to_string());
            }
        }
    }

    let mut guard = WASM_LOADER_STORE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let store = match guard.as_mut() {
        Some(s) => s,
        None => {
            let s = WasmStore::new(&WASM_ENGINE)
                .map_err(|e| format!("cannot create tree-sitter wasm store: {e}"))?;
            *guard = Some(s);
            guard.as_mut().unwrap()
        }
    };

    let mut last_err = String::new();
    for candidate in &candidates {
        match store.load_language(candidate, bytes) {
            Ok(language) => {
                // Validate that a parser can actually bind this WASM language.
                let _ = new_parser_for(&language)?;
                return Ok(language);
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(format!(
        "cannot load wasm grammar for '{lang_name}': {last_err}"
    ))
}

/// Load a `.wasm` Tree-sitter grammar from disk.
pub fn load_grammar_from_wasm(
    path: &str,
    lang_name: &str,
    symbol: Option<&str>,
) -> Result<Language, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("cannot read wasm grammar '{path}': {e}"))?;
    let stem_name = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.strip_prefix("tree-sitter-").unwrap_or(s).replace('-', "_"));

    if let Ok(lang) = load_grammar_from_wasm_bytes(&bytes, lang_name, symbol) {
        return Ok(lang);
    }
    if let Some(stem) = stem_name
        && stem != lang_name.replace('-', "_")
    {
        return load_grammar_from_wasm_bytes(&bytes, &stem, symbol);
    }
    load_grammar_from_wasm_bytes(&bytes, lang_name, symbol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_wasm_bytes_return_clean_error() {
        let err = load_grammar_from_wasm_bytes(b"not a wasm module", "rust", None)
            .expect_err("invalid wasm bytes should fail cleanly");
        assert!(err.contains("cannot load wasm grammar"), "unexpected error: {err}");
    }

    #[test]
    fn missing_wasm_file_returns_clean_error() {
        let err = load_grammar_from_wasm("/nonexistent/tree-sitter-rust.wasm", "rust", None)
            .expect_err("missing wasm file should fail cleanly");
        assert!(err.contains("cannot read wasm grammar"), "unexpected error: {err}");
    }

    #[test]
    fn sample_wasm_grammars_load_and_parse() {
        let plugins_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("plugins");
        for lang in ["json", "toml", "janet", "rust", "sh"] {
            let wasm_path = plugins_dir
                .join(lang)
                .join("grammars")
                .join(format!("tree-sitter-{lang}.wasm"));
            if !wasm_path.is_file() {
                continue;
            }
            let language = load_grammar_from_wasm(wasm_path.to_str().unwrap(), lang, None)
                .unwrap_or_else(|e| panic!("{lang}: {e}"));
            assert!(language.is_wasm(), "{lang} should report is_wasm()");
            let mut parser = new_parser_for(&language).unwrap();
            assert!(parser.parse("x\n", None).is_some(), "{lang} failed to parse");
        }
    }

    #[test]
    #[ignore = "JIT-compiles all 53 .wasm grammars (~100s); run with --ignored"]
    fn all_bundled_wasm_grammars_load_and_parse() {
        let plugins_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("plugins");
        let Ok(entries) = std::fs::read_dir(&plugins_dir) else {
            return;
        };
        let mut loaded = 0usize;
        let mut failures = Vec::new();
        for entry in entries.flatten() {
            let lang = entry.file_name().to_string_lossy().into_owned();
            let wasm_path = entry
                .path()
                .join("grammars")
                .join(format!("tree-sitter-{lang}.wasm"));
            if !wasm_path.is_file() {
                continue;
            }
            match load_grammar_from_wasm(wasm_path.to_str().unwrap(), &lang, None) {
                Ok(language) => {
                    assert!(language.is_wasm(), "{lang} should report is_wasm()");
                    let mut parser = new_parser_for(&language).unwrap();
                    assert!(parser.parse("x\n", None).is_some(), "{lang} failed to parse");
                    loaded += 1;
                }
                Err(e) => failures.push(format!("{lang}: {e}")),
            }
        }
        assert!(
            failures.is_empty(),
            "failed to load wasm grammars:\n{}",
            failures.join("\n")
        );
        assert!(loaded >= 50, "expected at least 50 wasm grammars, loaded {loaded}");
    }
}
