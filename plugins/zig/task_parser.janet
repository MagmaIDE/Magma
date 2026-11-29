# Zig task output parser (zig build, zig test).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-zig-diag [line]
  (def parts (string/split ":" line))
  (when (>= (length parts) 4)
    (def p (string/trim (get parts 0)))
    (def ln (scan-number (get parts 1)))
    (when (and ln (string/has-suffix? ".zig" p))
      (def sev (string/trim (get parts 3 "")))
      (when (or (= sev "error") (= sev "warning"))
        (def msg (string/trim (string/join (array/slice parts 4) ":")))
        @{:kind (if (= sev "warning") :warning :error)
          :title msg :path p :line ln :details line}))))

(defn- parse-zig [ctx]
  (def cmd (string (get ctx :command "") " " (string/join (get ctx :args @[]) " ")))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def combined (string (get ctx :stdout "") "\n" (get ctx :stderr "")))
  (def lines (string/split "\n" combined))
  (def is-test (not (nil? (string/find "test" cmd))))
  (def items @[])
  (each raw lines
    (when-let [d (parse-zig-diag (string/trim raw))]
      (array/push items d)))
  (def ok (= exit-code 0))
  (def errs (length (filter |(= ($ :kind) :error) items)))
  (def title (cond (and is-test ok) "All tests passed"
                   is-test "Tests failed"
                   ok "Build succeeded"
                   "Build failed"))
  (def summary (cond ok dur
                     (> errs 0) (string errs (if (= errs 1) " error" " errors") " · " dur)
                     (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind (if is-test :test :build)
    :title title :summary summary :items items})

(task/register-parser "zig-toolchain" "zig" parse-zig)
