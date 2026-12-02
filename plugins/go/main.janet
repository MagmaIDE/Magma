# Go plugin entry — evaluated once at enable time with the plugin's
# capability context active.

(defn- go-counterpart-path [path]
  (cond
    (string/has-suffix? "_test.go" path)
    (string (string/slice path 0 (- (length path) 8)) ".go")
    (string/has-suffix? ".go" path)
    (string (string/slice path 0 (- (length path) 3)) "_test.go")
    nil))

(language/setup-plugin
  {:id "go"
   :formatter {:command "gofmt" :args @[]}
   :task-parser {:id "go-toolchain" :matcher "go"}
   :doctor {:label "Go"
            :tools ["go" "gopls" "dlv" "goimports" "gofmt" "golangci-lint"]}
   :counterpart {:fn go-counterpart-path
                 :err "Current buffer is not a .go file"}
   :test-at-cursor {:err "No Test/Benchmark function found at or above cursor"}})

# ── Test & benchmark detection + run-gutter ──────────────────────────────────

(defn- go-extract-test-or-bench [trimmed]
  (cond
    (string/has-prefix? "func Test" trimmed)
    (when-let [paren (string/find "(" trimmed)]
      {:kind :test :name (string/trim (string/slice trimmed 5 paren))})
    (string/has-prefix? "func Benchmark" trimmed)
    (when-let [paren (string/find "(" trimmed)]
      {:kind :bench :name (string/trim (string/slice trimmed 5 paren))})
    nil))

(defn- go-run-match [m]
  (def name (get m :name))
  (if (= (get m :kind) :bench)
    (task/run (string "go bench " name) "go"
              @["test" "-v" "-run" "^$" "-bench" (string "^" name "$") "./..."])
    (task/run (string "go test " name) "go"
              @["test" "-v" "-run" (string "^" name "$") "./..."])))

(run-gutter/register-handler "go"
  (fn [trimmed _lines _idx] (go-extract-test-or-bench trimmed))
  (fn [_buf _line m] (go-run-match m)))

(command/define "go-mod-tidy"
  (fn [&]
    (task/run "go mod tidy" "go" @["mod" "tidy"])))

(keymap/set "space c m" "go-mod-tidy" :go-mode)
