# Elixir task output parser (mix compile, mix test, mix credo).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-mix [ctx]
  (def args (get ctx :args @[]))
  (def sub (if (> (length args) 0) (get args 0 "") ""))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def combined (string (get ctx :stdout "") "\n" (get ctx :stderr "")))
  (def lines (string/split "\n" combined))
  (def is-test (= sub "test"))
  (def items @[])
  (var summary-line nil)
  (each raw lines
    (def t (string/trim raw))
    (cond
      (and (string/find " tests, " t) (string/find " failure" t))
      (set summary-line t)
      (string/has-prefix? "** (" t)
      (array/push items @{:kind :error :title t :details combined})
      (string/has-prefix? "warning: " t)
      (array/push items @{:kind :warning :title (string/slice t 9) :details raw})))
  (def ok (= exit-code 0))
  (def errs (length (filter |(= ($ :kind) :error) items)))
  (def title (cond (and is-test ok) "All tests passed"
                   is-test "Tests failed"
                   ok "Build succeeded"
                   "Build failed"))
  (def summary (cond summary-line (string summary-line " · " dur)
                     ok dur
                     (> errs 0) (string errs (if (= errs 1) " error" " errors") " · " dur)
                     (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind (if is-test :test :build)
    :title title :summary summary :items items})

(task/register-parser "elixir-mix" "mix" parse-mix)
