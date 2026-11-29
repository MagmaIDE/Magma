# Swift task output parser (swift build, swift test, swift run).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-swift-diag [line]
  (def parts (string/split ":" line))
  (when (>= (length parts) 4)
    (def p (string/trim (get parts 0)))
    (def ln (scan-number (get parts 1)))
    (when (and ln (string/has-suffix? ".swift" p))
      (def sev (string/trim (get parts 3 "")))
      (when (or (= sev "error") (= sev "warning"))
        (def msg (string/trim (string/join (array/slice parts 4) ":")))
        @{:kind (if (= sev "warning") :warning :error)
          :title msg :path p :line ln :details line}))))

(defn- parse-swift [ctx]
  (def cmd (string (get ctx :command "") " " (string/join (get ctx :args @[]) " ")))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def combined (string (get ctx :stdout "") "\n" (get ctx :stderr "")))
  (def lines (string/split "\n" combined))
  (def is-test (not (nil? (string/find " test" cmd))))
  (def items @[])
  (var passed 0) (var failed 0)
  (each raw lines
    (def t (string/trim raw))
    (cond
      (parse-swift-diag t) (array/push items (parse-swift-diag t))
      (and (string/has-prefix? "Test Case " t) (string/find " passed " t))
      (do (++ passed) (array/push items @{:kind :test-pass :title t}))
      (and (string/has-prefix? "Test Case " t) (string/find " failed " t))
      (do (++ failed) (array/push items @{:kind :test-fail :title t :details combined}))))
  (def ok (and (= exit-code 0) (= failed 0)))
  (def errs (length (filter |(or (= ($ :kind) :error) (= ($ :kind) :test-fail)) items)))
  (def title (cond (and is-test ok) "All tests passed"
                   is-test (if (> failed 0) (string failed (if (= failed 1) " test failed" " tests failed")) "Tests failed")
                   ok "Build succeeded"
                   "Build failed"))
  (def summary (cond (and is-test (> (+ passed failed) 0))
                     (string passed " passed" (if (> failed 0) (string ", " failed " failed") "") " · " dur)
                     ok dur
                     (> errs 0) (string errs (if (= errs 1) " error" " errors") " · " dur)
                     (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind (if is-test :test :build)
    :title title :summary summary :items items})

(task/register-parser "swift-toolchain" "swift" parse-swift)
