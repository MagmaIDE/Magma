# Python plugin entry — evaluated once at enable time with the plugin's
# capability context active.

(defn- python-counterpart-path [path]
  (when (string/has-suffix? ".py" path)
    (def sep (or (last (string/find-all "/" path)) -1))
    (def dir (if (>= sep 0) (string/slice path 0 (+ sep 1)) ""))
    (def base (string/slice path (+ sep 1)))
    (if (string/has-prefix? "test_" base)
      (string dir (string/slice base 5))
      (string dir "test_" base))))

(language/setup-plugin
  {:id "python"
   :formatter {:command "black" :args @["-q" "-"]}
   :task-parser {:id "python-toolchain"
                 :matcher @["python" "python3" "uv" "pytest" "mypy" "ruff"]}
   :doctor {:label "Python"
            :tools ["python3" "pytest" "pylsp" "pyright-langserver" "ruff" "black" "mypy" "uv" "debugpy"]}
   :counterpart {:fn python-counterpart-path
                 :err "Current buffer is not a .py file"}
   :test-at-cursor {:err "No test_* function found at or above cursor"}})

# ── Test detection (pytest / unittest) & run-gutter ──────────────────────────

(defn- python-extract-test [trimmed]
  (var s trimmed)
  (when (string/has-prefix? "async " s)
    (set s (string/slice s 6)))
  (when (string/has-prefix? "def test_" s)
    (when-let [paren (string/find "(" s)]
      (def name (string/trim (string/slice s 4 paren)))
      (when (> (length name) 0) name))))

(defn- python-run-single-test [path name]
  (def py (or (option/get "python-interpreter") "python3"))
  (if path
    (task/run (string "pytest " name) py @["-m" "pytest" "-v" (string path "::" name)])
    (task/run (string "pytest " name) py @["-m" "pytest" "-v" "-k" name])))

(run-gutter/register-handler "python"
  (fn [trimmed _lines _idx] (python-extract-test trimmed))
  (fn [buf _line name]
    (python-run-single-test (try (buffer/path buf) ([_] nil)) name)))

(command/define "python-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (let [py (or (option/get "python-interpreter") "python3")]
          (task/run (string "python " path) py @[path]))
        (editor/echo "Save buffer to a file before running" "error")))))

(keymap/set "space c r" "python-run-current-file" :python-mode)
