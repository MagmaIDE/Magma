# Go task output parser (go build, go test, go vet, go run).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-go-loc [line]
  (def parts (string/split ":" line))
  (when (>= (length parts) 3)
    (def p (string/trim (get parts 0)))
    (def ln (scan-number (get parts 1)))
    (when (and ln (string/has-suffix? ".go" p))
      (def col (scan-number (get parts 2)))
      (def msg-start (if col 3 2))
      {:path p :line ln :msg (string/trim (string/join (array/slice parts msg-start) ":"))})))

(defn- parse-go-test [lines exit-code dur]
  (def items @[])
  (def fail-buf @{})
  (var cur-test nil)
  (var passed 0) (var failed 0) (var skipped 0)
  (each raw lines
    (def t (string/trim raw))
    (cond
      (string/has-prefix? "=== RUN " t)
      (do (set cur-test (string/trim (string/slice t 8)))
          (put fail-buf cur-test @[]))

      (string/has-prefix? "--- PASS: " t)
      (do (def name (get (string/split " " (string/trim (string/slice t 10))) 0 ""))
          (++ passed)
          (array/push items @{:kind :test-pass :title name})
          (set cur-test nil))

      (string/has-prefix? "--- FAIL: " t)
      (do (def name (get (string/split " " (string/trim (string/slice t 10))) 0 ""))
          (++ failed)
          (def blk (string/trim (string/join (get fail-buf name @[]) "\n")))
          (var sub "")
          (var loc nil)
          (each l (get fail-buf name @[])
            (when (empty? sub)
              (if-let [gl (parse-go-loc (string/trim l))]
                (do (set loc gl) (set sub (gl :msg)))
                (when (> (length (string/trim l)) 0) (set sub (string/trim l))))))
          (def item @{:kind :test-fail :title name :subtitle sub :details blk})
          (when loc (put item :path (loc :path)) (put item :line (loc :line)))
          (array/push items item)
          (set cur-test nil))

      (string/has-prefix? "--- SKIP: " t)
      (do (def name (get (string/split " " (string/trim (string/slice t 10))) 0 ""))
          (++ skipped)
          (array/push items @{:kind :test-skip :title name})
          (set cur-test nil))

      cur-test
      (array/push (get fail-buf cur-test) raw)

      (when-let [gl (parse-go-loc t)]
        (array/push items @{:kind :error :title (gl :msg) :path (gl :path) :line (gl :line) :details raw}))))

  (def ordered @[])
  (each i items (when (or (= (i :kind) :test-fail) (= (i :kind) :error)) (array/push ordered i)))
  (each i items (when (and (not= (i :kind) :test-fail) (not= (i :kind) :error)) (array/push ordered i)))

  (def ok (and (= exit-code 0) (= failed 0)))
  (def title (cond ok (if (= passed 0) "Tests passed" "All tests passed")
                   (> failed 0) (string failed (if (= failed 1) " test failed" " tests failed"))
                   "Tests failed"))
  (def summary (if (> (+ passed failed skipped) 0)
                 (string passed " passed"
                         (if (> failed 0) (string ", " failed " failed") "")
                         (if (> skipped 0) (string ", " skipped " skipped") "")
                         " · " dur)
                 (if ok dur (string "Exited with code " exit-code " · " dur))))
  @{:status (if ok :success :failed) :kind :test :title title :summary summary :items ordered})

(defn- parse-go [ctx]
  (def args (get ctx :args @[]))
  (def sub (if (> (length args) 0) (get args 0 "")
             (get (string/split " " (string/trim (get ctx :command ""))) 1 "")))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def lines (string/split "\n" (string (get ctx :stdout "") "\n" (get ctx :stderr ""))))
  (if (= sub "test")
    (parse-go-test lines exit-code dur)
    (let [items @[]]
      (each raw lines
        (when-let [gl (parse-go-loc (string/trim raw))]
          (array/push items @{:kind (if (= sub "vet") :warning :error)
                              :title (gl :msg) :path (gl :path) :line (gl :line) :details raw})))
      (def ok (= exit-code 0))
      (def title (case sub
                   "vet" (if ok "Go vet passed" "Go vet failed")
                   "run" (if ok "Run completed" "Run failed")
                   (if ok "Build succeeded" "Build failed")))
      (def summary (cond ok dur
                         (> (length items) 0) (string (length items) (if (= (length items) 1) " error" " errors") " · " dur)
                         (string "Exited with code " exit-code " · " dur)))
      @{:status (if ok :success :failed) :kind (case sub "vet" :check "run" :run :build)
        :title title :summary summary :items items})))

(task/register-parser "go-toolchain" "go" parse-go)
