# Python task output parser (pytest, python, uv, mypy, ruff).

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- parse-py-diag [line]
  (def parts (string/split ":" line))
  (when (>= (length parts) 3)
    (def p (string/trim (get parts 0)))
    (def ln (scan-number (get parts 1)))
    (when (and ln (string/has-suffix? ".py" p))
      (def col (scan-number (get parts 2)))
      (def rest (string/trim (string/join (array/slice parts (if col 3 2)) ":")))
      (def kind (if (string/has-prefix? "warning:" rest) :warning :error))
      (def msg (cond (string/has-prefix? "error:" rest) (string/trim (string/slice rest 6))
                     (string/has-prefix? "warning:" rest) (string/trim (string/slice rest 8))
                     rest))
      {:kind kind :path p :line ln :title msg :details line})))

(defn- parse-pytest [lines exit-code dur]
  (def items @[])
  (def fail-blocks @{})
  (var cur-fail nil)
  (var cur-buf @[])
  (var passed 0) (var failed 0) (var skipped 0)
  (defn flush-fail []
    (when cur-fail
      (put fail-blocks cur-fail (string/trim (string/join cur-buf "\n")))
      (set cur-fail nil) (set cur-buf @[])))
  (each raw lines
    (def t (string/trim raw))
    (cond
      (and (string/has-prefix? "____" t) (string/has-suffix? "____" t))
      (do (flush-fail)
          (set cur-fail (string/trim (string/replace-all "_" " " t))))
      (and cur-fail (string/has-prefix? "====" t))
      (flush-fail)
      cur-fail
      (array/push cur-buf raw)
      (string/find " PASSED" t)
      (do (++ passed) (array/push items @{:kind :test-pass :title (string/trim (string/slice t 0 (string/find " PASSED" t)))}))
      (string/find " FAILED" t)
      (do (++ failed) (array/push items @{:kind :test-fail :title (string/trim (string/slice t 0 (string/find " FAILED" t)))}))
      (string/find " SKIPPED" t)
      (do (++ skipped) (array/push items @{:kind :test-skip :title (string/trim (string/slice t 0 (string/find " SKIPPED" t)))}))))
  (flush-fail)

  (def ordered @[])
  (each i items
    (when (= (i :kind) :test-fail)
      (eachp [k blk] fail-blocks
        (when (string/find (string/replace-all " " "_" k) (i :title))
          (put i :details blk)
          (each l (string/split "\n" blk)
            (when (and (nil? (i :subtitle)) (string/has-prefix? "E   " (string/trim l)))
              (put i :subtitle (string/trim (string/slice (string/trim l) 4)))))))
      (array/push ordered i)))
  (each i items (when (not= (i :kind) :test-fail) (array/push ordered i)))

  (def ok (and (= exit-code 0) (= failed 0)))
  (def title (cond ok "All tests passed"
                   (> failed 0) (string failed (if (= failed 1) " test failed" " tests failed"))
                   "Tests failed"))
  (def summary (if (> (+ passed failed skipped) 0)
                 (string passed " passed"
                         (if (> failed 0) (string ", " failed " failed") "")
                         (if (> skipped 0) (string ", " skipped " skipped") "")
                         " · " dur)
                 (if ok dur (string "Exited with code " exit-code " · " dur))))
  @{:status (if ok :success :failed) :kind :test :title title :summary summary :items ordered})

(defn- parse-traceback [lines]
  (var in-tb false)
  (var tb @[])
  (var last-loc nil)
  (each raw lines
    (when (string/has-prefix? "Traceback (most recent call last):" (string/trim raw))
      (set in-tb true) (set tb @[]))
    (when in-tb
      (array/push tb raw)
      (when-let [fi (string/find "File \"" raw)]
        (def after (string/slice raw (+ fi 6)))
        (when-let [q (string/find "\"" after)]
          (def p (string/slice after 0 q))
          (when-let [li (string/find "line " after)]
            (def rest (string/slice after (+ li 5)))
            (def comma (or (string/find "," rest) (length rest)))
            (when-let [ln (scan-number (string/slice rest 0 comma))]
              (set last-loc {:path p :line ln})))))))
  (when (> (length tb) 0)
    (def err-line (string/trim (get tb (- (length tb) 1) "Python error")))
    (def item @{:kind :error :title err-line :details (string/trim (string/join tb "\n"))})
    (when last-loc (put item :path (last-loc :path)) (put item :line (last-loc :line)))
    item))

(defn- parse-python [ctx]
  (def cmd (string (get ctx :command "") " " (string/join (get ctx :args @[]) " ")))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def lines (string/split "\n" (string (get ctx :stdout "") "\n" (get ctx :stderr ""))))
  (if (string/find "pytest" cmd)
    (parse-pytest lines exit-code dur)
    (let [items @[]
          ok (= exit-code 0)]
      (each raw lines
        (when-let [d (parse-py-diag (string/trim raw))] (array/push items d)))
      (when (and (not ok) (= (length items) 0))
        (when-let [tb (parse-traceback lines)] (array/push items tb)))
      (def is-check (or (string/find "mypy" cmd) (string/find "ruff" cmd)))
      (def title (if is-check
                   (if ok "Check passed" "Check failed")
                   (if ok "Run completed" "Run failed")))
      (def summary (cond ok dur
                         (> (length items) 0) (string (length items) (if (= (length items) 1) " error" " errors") " · " dur)
                         (string "Exited with code " exit-code " · " dur)))
      @{:status (if ok :success :failed) :kind (if is-check :check :run)
        :title title :summary summary :items items})))

(task/register-parser "python-toolchain" @["python" "python3" "uv" "pytest" "mypy" "ruff"] parse-python)
