# Java plugin entry — evaluated once at enable time with the plugin's
# capability context active, so every handler registered here carries
# those capabilities when it later fires.

(semantic/register-provider "java" "treesitter")
(semantic/register-provider "java" "lsp")

(when-let [dir (dyn :magma/plugin-dir)]
  (dofile (string dir "/task_parser.janet")))

# ── Major mode ───────────────────────────────────────────────────────────────

(major-mode/define "java-mode"
  {:parent "prog"
   :layers [:java-mode]
   :setup (fn []
            (def width (option/get "java-indent-width"))
            (option/set-local "tab-width" width)
            (option/set-local "indent-width" width))})

# ── Formatting ───────────────────────────────────────────────────────────────

(formatter/register "java" {:command "google-java-format" :args @["-"]})

# ── Test detection (JUnit @Test) & run-gutter ────────────────────────────────

(defn- java-extract-method-name [trimmed]
  (when-let [paren (string/find "(" trimmed)]
    (def before (string/trim (string/slice trimmed 0 paren)))
    (def parts (filter (fn [p] (> (length p) 0)) (string/split " " before)))
    (when (>= (length parts) 2)
      (last parts))))

(defn- java-test-on-line [trimmed lines idx]
  (when-let [name (java-extract-method-name trimmed)]
    (var found false)
    (var j (- idx 1))
    (while (and (>= j 0) (>= j (- idx 4)))
      (def prev (string/trim (get lines j "")))
      (cond
        (empty? prev) (break)
        (or (= prev "@Test")
            (string/has-prefix? "@Test(" prev)
            (string/has-prefix? "@ParameterizedTest" prev))
        (do (set found true) (break))
        (string/has-prefix? "@" prev) (-- j)
        (break)))
    (when found name)))

(defn- java-run-single-test [name]
  (task/run (string "test " name) "mvn" @["test" (string "-Dtest=*#" name)]))

(run-gutter/register-handler "java" java-test-on-line
  (fn [_buf _line name] (java-run-single-test name)))

# ── Java IDE commands ────────────────────────────────────────────────────────

(command/define "java-run-test-at-cursor"
  (fn [&]
    (when-let [buf (buffer/current)]
      (def lines (string/split "\n" (buffer/slice buf 0 (buffer/len buf))))
      (var i (min (buffer/line-of buf (or (buffer/cursor buf) 0))
                  (max 0 (- (length lines) 1))))
      (var target nil)
      (while (>= i 0)
        (when-let [name (java-test-on-line (string/trim (get lines i "")) lines i)]
          (set target name)
          (break))
        (-- i))
      (if target
        (java-run-single-test target)
        (editor/echo "No @Test method found at or above cursor" "error")))))

(command/define "java-run-current-file"
  (fn [&]
    (when-let [buf (buffer/current)]
      (if-let [path (buffer/path buf)]
        (task/run (string "java " path) "java" @[path])
        (editor/echo "Save buffer to a file before running" "error")))))

(command/define "java-doctor"
  (fn [&]
    (def tools ["java" "javac" "mvn" "gradle" "jdtls" "google-java-format"])
    (def parts @[])
    (each t tools
      (array/push parts (string t ":" (if (toolchain/find-extended t) "ok" "missing"))))
    (editor/echo (string "Java doctor — " (string/join parts "  ")))))

# ── Mode keybindings ─────────────────────────────────────────────────────────

(keymap/set "g t" "lsp-type-definition" :java-mode)
(keymap/set "g i" "lsp-implementation" :java-mode)
(keymap/set "space c t" "java-run-test-at-cursor" :java-mode)
(keymap/set "space c r" "java-run-current-file" :java-mode)

# ── Frameworks ───────────────────────────────────────────────────────────────

(framework/register {:id "spring" :name "Spring Boot" :kind "backend" :files [] :dep-file "pom.xml" :dep-keys ["spring-boot"]})
