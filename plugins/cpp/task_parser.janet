# C / C++ task output parser (cmake, ctest, make, meson, clang-tidy).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-gcc-diag [line]
  (def parts (string/split ":" line))
  (when (>= (length parts) 4)
    (def p (string/trim (get parts 0)))
    (def ln (scan-number (get parts 1)))
    (when (and ln (or (string/find "." p) (string/find "/" p)))
      (def has-col (scan-number (get parts 2)))
      (def sev-idx (if has-col 3 2))
      (def sev (string/trim (get parts sev-idx "")))
      (when (or (= sev "error") (= sev "fatal error") (= sev "warning"))
        (def msg (string/trim (string/join (array/slice parts (+ sev-idx 1)) ":")))
        @{:kind (if (= sev "warning") :warning :error)
          :title msg :path p :line ln :details line}))))

(defn- parse-c-task [ctx]
  (def cmd (string (get ctx :command "") " " (string/join (get ctx :args @[]) " ")))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def combined (string (get ctx :stdout "") "\n" (get ctx :stderr "")))
  (def lines (string/split "\n" combined))
  (def is-test (or (string/find "ctest" cmd) (string/find " test" cmd)))
  (def items @[])
  (var passed 0) (var failed 0)
  (each raw lines
    (def t (string/trim raw))
    (cond
      (parse-gcc-diag t)
      (array/push items (parse-gcc-diag t))

      (and (string/find "Test #" t) (string/find "Passed" t))
      (do (++ passed) (array/push items @{:kind :test-pass :title t}))

      (and (string/find "Test #" t) (string/find "Failed" t))
      (do (++ failed) (array/push items @{:kind :test-fail :title t :details combined}))))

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

(task/register-parser "c-cpp-toolchain" @["cmake" "ctest" "make" "meson" "clang-tidy"] parse-c-task)
