# Ruby plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "ruby" "treesitter")
(semantic/register-provider "ruby" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "ruby-mode"
  {:parent "prog"
   :layers [:ruby-mode]
   :setup (fn []
            (def width (option/get "ruby-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "ruby"
  {:command "rubocop" :args @["--auto-correct" "--stdin" "dummy.rb"]})

# ── Test detection (Minitest / RSpec) & run-gutter ───────────────────────────

(defn- ruby-extract-test [trimmed]
  (cond
    (string/has-prefix? "def test_" trimmed)
    {:kind :minitest :name (string/trim (string/slice trimmed 4))}
    (or (string/has-prefix? "it \"" trimmed) (string/has-prefix? "it '" trimmed))
    (let [q (string/slice trimmed 3 4)]
      (when-let [q2 (string/find q trimmed 4)]
        {:kind :rspec :name (string/slice trimmed 4 q2)}))
    nil))

(defn- ruby-run-match [path line m]
  (if (= (get m :kind) :rspec)
    (if path
      (task/run (string "rspec " (get m :name)) "bundle"
                @["exec" "rspec" (string path ":" (+ line 1))])
      (task/run (string "rspec " (get m :name)) "bundle"
                @["exec" "rspec" "-e" (get m :name)]))
    (if path
      (task/run (string "ruby test " (get m :name)) "ruby"
                @["-Ilib:test" path "-n" (get m :name)])
      (task/run (string "rake test " (get m :name)) "bundle"
                @["exec" "rake" "test"]))))

(run-gutter/register-handler "ruby"
  (fn [trimmed _lines _idx] (ruby-extract-test trimmed))
  (fn [buf line m] (ruby-run-match (try (buffer/path buf) ([_] nil)) line m)))

# ── Ruby IDE commands ────────────────────────────────────────────────────────

(defn- ruby-counterpart-path [path]
  (cond
    (string/has-suffix? "_spec.rb" path)
    (string (string/slice path 0 (- (length path) 8)) ".rb")
    (string/has-suffix? "_test.rb" path)
    (string (string/slice path 0 (- (length path) 8)) ".rb")
    (string/has-suffix? ".rb" path)
    (string (string/slice path 0 (- (length path) 3)) "_spec.rb")
    nil))

(command/define "ruby-toggle-test-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (when-let [path (buffer/path buf)]
        (if-let [target (ruby-counterpart-path path)]
          (command/run "open-file" :path target)
          (editor/echo "Current buffer is not a .rb file" "error"))))))

(command/define "ruby-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (var target-line 0)
      (while (>= i 0)
        (when-let [m (ruby-extract-test (string/trim (get lines i "")))]
          (set target m)
          (set target-line i)
          (break))
        (-- i))
      (if target
        (ruby-run-match (buffer/path buf) target-line target)
        (editor/echo "No Minitest/RSpec test found at or above cursor" "error")))))

(command/define "ruby-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "ruby " path) "ruby" @[path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "ruby-doctor"
  (fn [&]
    (def tools ["ruby" "bundle" "rake" "rspec" "solargraph" "ruby-lsp" "rubocop" "rdbg"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Ruby doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :ruby-mode)
(keymap/set "g i" "lsp-implementation" :ruby-mode)
(keymap/set "space c a" "ruby-toggle-test-file" :ruby-mode)
(keymap/set "space c t" "ruby-run-test-at-cursor" :ruby-mode)
(keymap/set "space c r" "ruby-run-current-file" :ruby-mode)

# ── Frameworks ───────────────────────────────────────────────────────────────

(framework/register {:id "rails" :name "Ruby on Rails" :kind "backend" :files ["config/routes.rb"] :dep-file "Gemfile" :dep-keys ["rails"]})
