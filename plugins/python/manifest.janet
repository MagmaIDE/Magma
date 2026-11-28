# Python language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about Python: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "python"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["python"]
   :extensions {"python" ["py" "pyi" "pyw"]}
   :lsp {"python" {:markers ["pyproject.toml" "setup.py" "requirements.txt" "Pipfile" "poetry.lock" "uv.lock"]
                   :single-file true}}
   :toolchains [{:id "python.uv"
                 :language "python"
                 :detect ["uv.lock"]
                 :debug {:adapter "debugpy"}
                 :lifecycle ["sync" "test" "run" "lint" "format" "typecheck"]
                 :actions {"sync"      {:program "uv" :args ["sync"]}
                           "test"      {:program "uv" :args ["run" "pytest"] :debuggable true}
                           "run"       {:program "uv" :args ["run" "python" "main.py"] :debuggable true}
                           "lint"      {:program "uv" :args ["run" "ruff" "check" "."]}
                           "format"    {:program "uv" :args ["run" "ruff" "format" "."]}
                           "typecheck" {:program "uv" :args ["run" "mypy" "."]}}
                 :options [{:key "verbose" :label "Verbose pytest" :description "Increase test verbosity (-v)" :kind "bool" :default "false" :apply {:flag "-v"} :actions ["test"]}
                           {:key "stop-first" :label "Stop on first failure" :description "Exit pytest on first error (-x)" :kind "bool" :default "false" :apply {:flag "-x"} :actions ["test"]}
                           {:key "test-filter" :label "Test expression" :description "Only run tests matching expression (-k)" :kind "str" :apply {:flag-value "-k"} :actions ["test"]}
                           {:key "pythonpath" :label "PYTHONPATH" :description "Extra module search directories" :kind "str" :apply {:env "PYTHONPATH"} :actions ["run" "test"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to uv/python" :kind "str" :apply :split-args}]}
                {:id "python.toolchain"
                 :language "python"
                 :detect ["pyproject.toml" "setup.py" "requirements.txt" "Pipfile" "poetry.lock"]
                 :debug {:adapter "debugpy"}
                 :lifecycle ["test" "run" "lint" "format" "typecheck"]
                 :actions {"test"      {:program "python" :args ["-m" "pytest"] :debuggable true}
                           "run"       {:program "python" :args ["main.py"] :debuggable true}
                           "lint"      {:program "ruff" :args ["check" "."]}
                           "format"    {:program "black" :args ["."]}
                           "typecheck" {:program "mypy" :args ["."]}}
                 :options [{:key "verbose" :label "Verbose pytest" :description "Increase test verbosity (-v)" :kind "bool" :default "false" :apply {:flag "-v"} :actions ["test"]}
                           {:key "stop-first" :label "Stop on first failure" :description "Exit pytest on first error (-x)" :kind "bool" :default "false" :apply {:flag "-x"} :actions ["test"]}
                           {:key "test-filter" :label "Test expression" :description "Only run tests matching expression (-k)" :kind "str" :apply {:flag-value "-k"} :actions ["test"]}
                           {:key "pythonpath" :label "PYTHONPATH" :description "Extra module search directories" :kind "str" :apply {:env "PYTHONPATH"} :actions ["run" "test"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to python/pytest" :kind "str" :apply :split-args}]}]
   :capabilities [:process-execution :editor-access]})
