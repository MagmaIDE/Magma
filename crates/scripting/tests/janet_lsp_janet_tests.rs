#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn lsp_dir() -> String {
    repo_root()
        .join("plugins/janet/jlsp")
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn editor_exe_path_returns_running_binary() {
    janet_test!(_ed, {
        let got = scripting::eval_result("(editor/exe-path)").unwrap();
        assert!(got.starts_with('"') && got.ends_with('"'));
        assert!(got.len() > 2, "exe path should be non-empty: {got}");
    });
}

#[test]
fn bundled_janet_script_resolves_to_magma_exe() {
    janet_test!(_ed, {
        let plugin_root = repo_root()
            .join("plugins/janet")
            .to_string_lossy()
            .replace('\\', "/");
        let cmd = scripting::eval_result(&format!(
            r#"(do
                 (option/set "janet-lsp-command" "jlsp")
                 (install/resolve-lsp-command "janet" {{:plugin-root "{plugin_root}" :name "jlsp" :janet-script "jlsp/main.janet"}}))"#
        ))
        .unwrap();
        let exe = scripting::eval_result("(editor/exe-path)").unwrap();
        assert_eq!(cmd, exe);
    });
}

#[test]
fn janet_lsp_json_round_trips_objects_arrays_and_escapes() {
    janet_test!(_ed, {
        let dir = lsp_dir();
        let res = scripting::eval_result(&format!(
            r#"(do
                 (def j (dofile "{dir}/json.janet"))
                 (def enc ((get-in j ['encode :value]) @{{"a" 1 "b" @[true false :null "hi\n\"x\""]}}))
                 (def dec ((get-in j ['decode :value]) enc))
                 (and (= (get dec "a") 1)
                      (= (in (get dec "b") 0) true)
                      (= (in (get dec "b") 1) false)
                      (nil? (in (get dec "b") 2))
                      (= (in (get dec "b") 3) "hi\n\"x\"")))"#
        ))
        .unwrap();
        assert_eq!(res, "true");
    });
}

#[test]
fn janet_lsp_reader_extracts_spans_and_recovers_from_syntax_errors() {
    janet_test!(_ed, {
        let dir = lsp_dir();
        let res = scripting::eval_result(&format!(
            r#"(do
                 (def r (dofile "{dir}/reader.janet"))
                 (def s (dofile "{dir}/symbols.janet"))
                 (def parse-fn (get-in r ['parse-source :value]))
                 (def node-at (get-in r ['node-at :value]))
                 (def extract (get-in s ['extract-defs :value]))
                 (def good (parse-fn "(defn greet \"Say hi\" [name] (print name))\n(greet \"world\")"))
                 (def defs (extract (good :forms)))
                 (def hit (node-at (good :forms) 1 2))
                 (def bad (parse-fn "(defn broken [x] (+ x 1"))
                 (and (= (length (good :errors)) 0)
                      (= (length defs) 1)
                      (= ((in defs 0) :name) "greet")
                      (= ((in defs 0) :doc) "Say hi")
                      (= ((in defs 0) :params) "[name]")
                      (= (hit :value) "greet")
                      (= (length (bad :errors)) 2)))"#
        ))
        .unwrap();
        assert_eq!(res, "true");
    });
}

#[test]
fn janet_lsp_stdlib_loads_core_and_magma_api_conditionally() {
    janet_test!(_ed, {
        let dir = lsp_dir();
        let root = repo_root().to_string_lossy().replace('\\', "/");
        let res = scripting::eval_result(&format!(
            r#"(do
                 (def st (dofile "{dir}/stdlib.janet"))
                 (def core ((get-in st ['load-stdlib :value])))
                 (def magma ((get-in st ['load-magma-api :value]) "{root}" "{dir}"))
                 (def magma-ws? (get-in st ['magma-workspace? :value]))
                 (and (truthy? (get core "map"))
                      (truthy? (get core "defn"))
                      (truthy? (get magma "buffer/current"))
                      (truthy? (get magma "editor/exe-path"))
                      (truthy? (magma-ws? "{root}" "{root}/plugins/janet/main.janet" :auto))
                      (not (magma-ws? "/tmp/my-jpm-app" "/tmp/my-jpm-app/main.janet" :auto))
                      (truthy? (magma-ws? "/tmp/my-jpm-app" "/tmp/my-jpm-app/main.janet" true))))"#
        ))
        .unwrap();
        assert_eq!(res, "true");
    });
}

#[test]
fn janet_lsp_scope_tracks_lexical_bindings_destructuring_and_imports() {
    janet_test!(_ed, {
        let dir = lsp_dir();
        let res = scripting::eval_result(&format!(
            r#"(do
                 (def r (dofile "{dir}/reader.janet"))
                 (def sc (dofile "{dir}/scope.janet"))
                 (def parse-fn (get-in r ['parse-source :value]))
                 (def analyze (get-in sc ['analyze :value]))
                 (def parsed (parse-fn "(import ./json :as j)\n(defn f [x]\n  (let [[a b] x unused 1]\n    (+ a b (j/encode x))))"))
                 (def a (analyze (parsed :forms)))
                 (def unused (filter |(and (not ($ :used)) (not ($ :top-level))) (a :bindings)))
                 (def imps (a :imports))
                 (and (= (length imps) 1)
                      (= ((in imps 0) :spec) "./json")
                      (= ((in imps 0) :as) "j")
                      (= (length unused) 1)
                      (= ((in unused 0) :name) "unused")))"#
        ))
        .unwrap();
        assert_eq!(res, "true");
    });
}

#[test]
fn janet_lsp_formatter_indents_nested_forms() {
    janet_test!(_ed, {
        let dir = lsp_dir();
        let res = scripting::eval_result(&format!(
            r#"(do
                 (def rf (dofile "{dir}/refactor.janet"))
                 (def fmt (get-in rf ['format-source :value]))
                 (= (fmt "(defn f [x]\n(+ x 1))\n")
                    "(defn f [x]\n  (+ x 1))\n"))"#
        ))
        .unwrap();
        assert_eq!(res, "true");
    });
}
