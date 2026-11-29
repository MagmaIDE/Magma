# Dart task output parser (dart test, dart analyze, dart compile).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-dart [ctx]
  (def args (get ctx :args @[]))
  (def sub (if (> (length args) 0) (get args 0 "") ""))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def combined (string (get ctx :stdout "") "\n" (get ctx :stderr "")))
  (def lines (string/split "\n" combined))
  (def is-test (= sub "test"))
  (def items @[])
  (each raw lines
    (def t (string/trim raw))
    (cond
      (string/has-prefix? "error - " t)
      (array/push items @{:kind :error :title (string/slice t 8) :details raw})
      (string/has-prefix? "warning - " t)
      (array/push items @{:kind :warning :title (string/slice t 10) :details raw})
      (string/find "[E]" t)
      (array/push items @{:kind :test-fail :title t :details combined})))
  (def ok (= exit-code 0))
  (def errs (length (filter |(or (= ($ :kind) :error) (= ($ :kind) :test-fail)) items)))
  (def title (cond (and is-test ok) "All tests passed"
                   is-test "Tests failed"
                   (= sub "analyze") (if ok "Analyze passed" "Analyze failed")
                   ok "Build succeeded"
                   "Build failed"))
  (def summary (cond ok dur
                     (> errs 0) (string errs (if (= errs 1) " error" " errors") " · " dur)
                     (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind (case sub "test" :test "analyze" :check :build)
    :title title :summary summary :items items})

(task/register-parser "dart-toolchain" "dart" parse-dart)
