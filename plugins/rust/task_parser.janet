# Cargo / rustc task output parser for Magma's IntelliJ-style Task view.

(defn- fmt-dur [ms]
  (if (< ms 1000) (string ms "ms") (string/format "%.2fs" (/ ms 1000))))

(defn- strip-pkg-prefix [line]
  (if (string/has-prefix? "warning: " line)
    (let [rest (string/slice line 9) idx (string/find ": " rest)]
      (if (and idx (string/find "@" (string/slice rest 0 idx))
               (nil? (string/find " " (string/slice rest 0 idx))))
        (string/slice rest (+ idx 2))
        line))
    line))

(defn- parse-path-line [s]
  (def clean (if (string/has-suffix? ":" s) (string/slice s 0 (- (length s) 1)) s))
  (def parts (string/split ":" clean))
  (def n (length parts))
  (when (>= n 2)
    (def a (scan-number (get parts (- n 2))))
    (def b (scan-number (get parts (- n 1))))
    (cond
      (and a b (>= n 3)) {:path (string/join (array/slice parts 0 (- n 2)) ":") :line a}
      b {:path (string/join (array/slice parts 0 (- n 1)) ":") :line b})))

(defn- parse-loc [line]
  (when-let [arrow (string/find "--> " line)]
    (parse-path-line (string/trim (string/slice line (+ arrow 4))))))

(defn- diag-header [trimmed]
  (var found nil)
  (unless (or (string/has-prefix? "warning: `" trimmed)
              (string/has-prefix? "error: could not compile" trimmed)
              (string/has-prefix? "error: aborting due to" trimmed)
              (string/has-prefix? "error: test failed" trimmed))
    (each [pref kind] [["error[" :error] ["error: " :error] ["warning[" :warning] ["warning: " :warning]]
      (when (and (nil? found) (string/has-prefix? pref trimmed))
        (when-let [colon (string/find ": " trimmed)]
          (def head (string/slice trimmed 0 colon))
          (def code (if (string/has-suffix? "]" head)
                      (string/slice head (length pref) (- (length head) 1))
                      ""))
          (set found {:kind kind :code code :msg (string/trim (string/slice trimmed (+ colon 2)))})))))
  found)

(defn- parse-compiler-diags [lines]
  (def items @[])
  (var cur nil)
  (var buf @[])
  (defn flush-cur []
    (when cur
      (put cur :details (string/trim (string/join buf "\n")))
      (array/push items cur)
      (set cur nil)
      (set buf @[])))
  (each raw lines
    (def clean (strip-pkg-prefix (string/trim raw)))
    (def hdr (diag-header clean))
    (cond
      hdr (do (flush-cur)
              (set cur @{:kind (hdr :kind) :title (hdr :msg) :subtitle (hdr :code)})
              (array/push buf raw))
      (and cur (empty? clean)) (flush-cur)
      cur (do (when (nil? (cur :path))
                (when-let [loc (parse-loc clean)]
                  (put cur :path (loc :path))
                  (put cur :line (loc :line))))
              (array/push buf raw))))
  (flush-cur)
  items)

(defn- extract-failure-info [block]
  (var assertion nil) (var panic-line nil) (var loc nil)
  (each raw (string/split "\n" block)
    (def t (string/trim raw))
    (when (> (length t) 0)
      (when (and (nil? assertion) (string/find "assertion" t)) (set assertion t))
      (when (and (nil? panic-line) (string/find "panicked at " t))
        (set panic-line t)
        (set loc (parse-path-line (string/trim (string/slice t (+ (string/find "panicked at " t) 12))))))))
  {:summary (or assertion panic-line (string/trim (get (string/split "\n" block) 0 "")))
   :loc loc})

(defn- parse-result-count [line label]
  (when-let [idx (string/find label line)]
    (def before (string/trim (string/slice line 0 idx)))
    (def parts (string/split " " before))
    (or (scan-number (get parts (- (length parts) 1) "")) 0)))

(defn- parse-cargo-test [lines exit-code dur]
  (def tests @[])
  (def fail-blocks @{})
  (var cur-fail nil) (var cur-block @[]) (var pending-test nil)
  (var passed 0) (var failed 0) (var ignored 0)
  (var sum-passed 0) (var sum-failed 0) (var sum-ignored 0)
  (defn flush-fail []
    (when cur-fail
      (put fail-blocks cur-fail (string/trim (string/join cur-block "\n")))
      (set cur-fail nil) (set cur-block @[])))
  (each raw lines
    (def t (string/trim raw))
    (cond
      (and (string/has-prefix? "---- " t) (string/has-suffix? " stdout ----" t))
      (do (flush-fail) (set pending-test nil) (set cur-fail (string/slice t 5 (- (length t) 12))))

      (and cur-fail (or (= t "failures:") (string/has-prefix? "test result:" t)))
      (do (flush-fail)
          (when (string/has-prefix? "test result:" t)
            (+= sum-passed (or (parse-result-count t " passed") 0))
            (+= sum-failed (or (parse-result-count t " failed") 0))
            (+= sum-ignored (or (parse-result-count t " ignored") 0))))

      cur-fail (array/push cur-block raw)

      (string/has-prefix? "test result:" t)
      (do (set pending-test nil)
          (+= sum-passed (or (parse-result-count t " passed") 0))
          (+= sum-failed (or (parse-result-count t " failed") 0))
          (+= sum-ignored (or (parse-result-count t " ignored") 0)))

      (and (string/has-prefix? "test " t) (string/find " ... " t))
      (let [dots (string/find " ... " t)
            name (string/trim (string/slice t 5 dots))
            tail (string/trim (string/slice t (+ dots 5)))]
        (cond
          (or (= tail "ok") (string/has-prefix? "ok " tail))
          (do (++ passed) (set pending-test nil) (array/push tests @{:kind :test-pass :title name}))
          (or (= tail "FAILED") (string/has-prefix? "FAILED " tail))
          (do (++ failed) (set pending-test nil) (array/push tests @{:kind :test-fail :title name}))
          (or (= tail "ignored") (string/has-prefix? "ignored" tail))
          (do (++ ignored) (set pending-test nil) (array/push tests @{:kind :test-skip :title name}))
          # --nocapture interleaves stdout between "test name ... " and "ok"/"FAILED"
          (set pending-test name)))

      (and pending-test (or (= t "ok") (string/has-prefix? "ok " t)))
      (do (++ passed) (array/push tests @{:kind :test-pass :title pending-test}) (set pending-test nil))

      (and pending-test (or (= t "FAILED") (string/has-prefix? "FAILED " t)))
      (do (++ failed) (array/push tests @{:kind :test-fail :title pending-test}) (set pending-test nil))))
  (flush-fail)

  (def total-passed (max passed sum-passed))
  (def total-failed (max failed sum-failed))
  (def total-ignored (max ignored sum-ignored))

  (def items @[])
  (each item tests
    (when (= (item :kind) :test-fail)
      (when-let [blk (get fail-blocks (item :title))]
        (def info (extract-failure-info blk))
        (put item :subtitle (info :summary))
        (put item :details blk)
        (when-let [loc (info :loc)] (put item :path (loc :path)) (put item :line (loc :line))))
      (array/push items item)))
  (def diags (parse-compiler-diags lines))
  (each d diags (array/push items d))
  (each item tests (when (not= (item :kind) :test-fail) (array/push items item)))

  (def ok (and (= exit-code 0) (= total-failed 0)))
  (def errs (length (filter |(= ($ :kind) :error) diags)))
  (def title (cond ok (if (= total-passed 0) "No tests ran" "All tests passed")
                   (> total-failed 0) (string total-failed (if (= total-failed 1) " test failed" " tests failed"))
                   (> errs 0) "Test build failed"
                   "Tests failed"))
  (def summary (cond (> (+ total-passed total-failed total-ignored) 0)
                     (string total-passed " passed"
                             (if (> total-failed 0) (string ", " total-failed " failed") "")
                             (if (> total-ignored 0) (string ", " total-ignored " ignored") "")
                             " · " dur)
                     (> errs 0) (string errs (if (= errs 1) " error" " errors") " · " dur)
                     (string "Exited with code " exit-code " · " dur)))
  @{:status (if ok :success :failed) :kind :test :title title :summary summary :items items})

(defn- subcommand-of [ctx]
  (def args (get ctx :args @[]))
  (if (> (length args) 0) (get args 0 "")
    (get (string/split " " (string/trim (get ctx :command ""))) 1 "")))

(defn- parse-cargo [ctx]
  (def sub (subcommand-of ctx))
  (def exit-code (get ctx :exit-code 0))
  (def dur (fmt-dur (get ctx :duration-ms 0)))
  (def lines (string/split "\n" (string (get ctx :stdout "") "\n" (get ctx :stderr ""))))
  (if (= sub "test")
    (parse-cargo-test lines exit-code dur)
    (let [diags (parse-compiler-diags lines)
          errs (length (filter |(= ($ :kind) :error) diags))
          warns (length (filter |(= ($ :kind) :warning) diags))
          ok (= exit-code 0)
          kind (case sub "check" :check "clippy" :check "run" :run :build)
          title (case sub
                  "check"  (if ok "Check succeeded" "Check failed")
                  "clippy" (if ok "Clippy passed" "Clippy failed")
                  "run"    (if ok "Run completed" "Run failed")
                  "doc"    (if ok "Docs built" "Doc build failed")
                  (if ok "Build succeeded" "Build failed"))
          summary (cond (and ok (> warns 0)) (string warns (if (= warns 1) " warning" " warnings") " · " dur)
                        ok dur
                        (> errs 0) (string errs (if (= errs 1) " error" " errors")
                                           (if (> warns 0) (string ", " warns (if (= warns 1) " warning" " warnings")) "")
                                           " · " dur)
                        (string "Exited with code " exit-code " · " dur))]
      @{:status (if ok :success :failed) :kind kind :title title :summary summary :items diags})))

(task/register-parser "rust-cargo" "cargo" parse-cargo)
