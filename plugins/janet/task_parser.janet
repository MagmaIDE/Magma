# Janet task output parser (jpm build, jpm test, janet).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-janet-task [ctx]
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
    (when (or (string/has-prefix? "error: " t) (string/find "compile error:" t))
      (array/push items @{:kind :error :title t :details combined})))
  (def ok (= exit-code 0))
  (def title (cond (and is-test ok) "All tests passed"
                   is-test "Tests failed"
                   ok "Build succeeded"
                   "Build failed"))
  (def summary (cond ok dur
                     (> (length items) 0) (string (length items) (if (= (length items) 1) " error" " errors") " · " dur)
                     (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind (if is-test :test :build)
    :title title :summary summary :items items})

(task/register-parser "janet-jpm" @["jpm" "janet"] parse-janet-task)
