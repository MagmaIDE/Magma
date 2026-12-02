# JavaScript / TypeScript task output parser (npm, npx, pnpm, tsc, vitest, jest, eslint).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-ts-error [line]
  (when-let [lp (string/find "(" line)]
    (when-let [rp (string/find "): " line)]
      (when (< lp rp)
        (def p (string/trim (string/slice line 0 lp)))
        (def coords (string/split "," (string/slice line (+ lp 1) rp)))
        (def ln (scan-number (get coords 0 "")))
        (def rest (string/trim (string/slice line (+ rp 3))))
        (when (and ln (or (string/has-prefix? "error " rest) (string/has-prefix? "warning " rest)))
          (def is-warn (string/has-prefix? "warning " rest))
          (def colon (string/find ": " rest))
          (def code (if colon (string/trim (string/slice rest (if is-warn 8 6) colon)) ""))
          (def msg (if colon (string/trim (string/slice rest (+ colon 2))) rest))
          @{:kind (if is-warn :warning :error) :title msg :subtitle code
            :path p :line ln :details line})))))

(defn- parse-js-task [ctx]
  (def cmd (string (get ctx :command "") " " (string/join (get ctx :args @[]) " ")))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def combined (string (get ctx :stdout "") "\n" (get ctx :stderr "")))
  (def lines (string/split "\n" combined))
  (def is-test (or (string/find " test" cmd) (string/find "vitest" cmd) (string/find "jest" cmd)))
  (def items @[])
  (var passed 0) (var failed 0)
  (each raw lines
    (def t (string/trim raw))
    (cond
      (parse-ts-error t)
      (array/push items (parse-ts-error t))

      (or (string/has-prefix? "✓ " t) (string/has-prefix? "✔ " t))
      (do (++ passed) (array/push items @{:kind :test-pass :title (string/trim (string/slice t 4))}))

      (or (string/has-prefix? "✕ " t) (string/has-prefix? "× " t) (string/has-prefix? "FAIL " t))
      (do (++ failed) (array/push items @{:kind :test-fail :title (string/trim t) :details combined}))))

  (def ordered @[])
  (each i items (when (or (= (i :kind) :error) (= (i :kind) :test-fail)) (array/push ordered i)))
  (each i items (when (and (not= (i :kind) :error) (not= (i :kind) :test-fail)) (array/push ordered i)))

  (def ok (and (= exit-code 0) (= failed 0)))
  (def errs (length (filter |(or (= ($ :kind) :error) (= ($ :kind) :test-fail)) ordered)))
  (def title (cond
               (and is-test ok) "All tests passed"
               is-test (if (> failed 0) (string failed (if (= failed 1) " test failed" " tests failed")) "Tests failed")
               ok "Build succeeded"
               "Build failed"))
  (def summary (cond
                 (and is-test (> (+ passed failed) 0))
                 (string passed " passed" (if (> failed 0) (string ", " failed " failed") "") " · " dur)
                 ok dur
                 (> errs 0) (string errs (if (= errs 1) " error" " errors") " · " dur)
                 (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind (if is-test :test :build)
    :title title :summary summary :items ordered})

(task/register-parser "js-ts-toolchain" @["npm" "npx" "pnpm" "tsc" "vitest" "jest" "eslint"] parse-js-task)
