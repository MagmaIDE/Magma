# Ruby task output parser (bundle exec rspec / rake / rubocop).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-ruby [ctx]
  (def cmd (string (get ctx :command "") " " (string/join (get ctx :args @[]) " ")))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def combined (string (get ctx :stdout "") "\n" (get ctx :stderr "")))
  (def lines (string/split "\n" combined))
  (def is-test (or (string/find "rspec" cmd) (string/find "test" cmd)))
  (def items @[])
  (var summary-line nil)
  (each raw lines
    (def t (string/trim raw))
    (cond
      (and (string/find " examples, " t) (string/find " failure" t))
      (set summary-line t)
      (and (string/find " runs, " t) (string/find " assertions," t))
      (set summary-line t)
      (string/has-prefix? "rspec ./" t)
      (array/push items @{:kind :test-fail :title (string/slice t 6) :details combined})))
  (def ok (= exit-code 0))
  (def title (cond (and is-test ok) "All tests passed"
                   is-test "Tests failed"
                   ok "Task succeeded"
                   "Task failed"))
  (def summary (cond summary-line (string summary-line " · " dur)
                     ok dur
                     (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind (if is-test :test :task)
    :title title :summary summary :items items})

(task/register-parser "ruby-bundle" @["bundle" "rspec"] parse-ruby)
