# Java / Kotlin task output parser (Maven, Gradle).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-jvm-diag [line]
  (def clean (cond
               (string/has-prefix? "[ERROR] " line) (string/trim (string/slice line 8))
               (string/has-prefix? "[WARNING] " line) (string/trim (string/slice line 10))
               (string/has-prefix? "e: " line) (string/trim (string/slice line 3))
               (string/has-prefix? "w: " line) (string/trim (string/slice line 3))
               line))
  (def is-warn (or (string/has-prefix? "[WARNING] " line) (string/has-prefix? "w: " line) (string/find ": warning:" clean)))
  (def is-err (or (string/has-prefix? "[ERROR] " line) (string/has-prefix? "e: " line) (string/find ": error:" clean)))
  (when (or is-err is-warn)
    (def p-end (or (string/find ".java:" clean) (string/find ".kt:" clean)))
    (if p-end
      (let [ext-len (if (string/find ".java:" clean) 5 3)
            p (string/trim (string/slice clean 0 (+ p-end ext-len)))
            rest (string/slice clean (+ p-end ext-len 1))
            parts (string/split ":" rest)
            ln (scan-number (get parts 0 ""))
            msg (string/trim (string/join (array/slice parts (if (scan-number (get parts 1 "")) 2 1)) ":"))]
        @{:kind (if is-warn :warning :error) :title (if (empty? msg) clean msg)
          :path p :line (or ln 0) :details line})
      (when (and is-err
                 (not (string/has-prefix? "->" clean))
                 (not (string/has-prefix? "To see the full" clean))
                 (not (string/has-prefix? "Re-run Maven" clean))
                 (not (string/has-prefix? "For more information" clean))
                 (not (string/has-prefix? "[Help " clean))
                 (> (length clean) 0))
        @{:kind :error :title clean :details line}))))

(defn- parse-jvm [ctx]
  (def cmd (string (get ctx :command "") " " (string/join (get ctx :args @[]) " ")))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def lines (string/split "\n" (string (get ctx :stdout "") "\n" (get ctx :stderr ""))))
  (def is-test (not (nil? (string/find "test" cmd))))
  (def items @[])
  (var test-summary nil)
  (each raw lines
    (def t (string/trim raw))
    (when (string/find "Tests run:" t) (set test-summary t))
    (when-let [d (parse-jvm-diag t)] (array/push items d)))
  (def ok (= exit-code 0))
  (def errs (length (filter |(= ($ :kind) :error) items)))
  (def title (cond
               (and is-test ok) "All tests passed"
               is-test "Tests failed"
               ok "Build succeeded"
               "Build failed"))
  (def summary (cond
                 test-summary (string test-summary " · " dur)
                 ok dur
                 (> errs 0) (string errs (if (= errs 1) " error" " errors") " · " dur)
                 (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind (if is-test :test :build)
    :title title :summary summary :items items})

(task/register-parser "jvm-toolchain" @["mvn" "mvnw" "gradle" "gradlew"] parse-jvm)
