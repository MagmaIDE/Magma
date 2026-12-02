# Entry-point run gutter — green ▶ next to `main` functions per language.
#
# Clicking a ▶ marker launches the project's `run` configuration (or the
# active run configuration if no `run` config is defined).  Language plugins
# can extend or override matchers via `(run-gutter/register lang pred)`.

(def *run-gutter-lines* @{})    # buf-id -> @{line-index true-or-entry}
(def *run-gutter-matchers* @{}) # lang   -> (fn [trimmed-line] bool)
(def *run-gutter-handlers* @{}) # lang   -> @[{:pred fn :handler fn :glyph str}]
(def *run-gutter-last-scan* @{}) # buf-id -> monotonic seconds from os/clock
(def- *run-gutter-debounce-s* 0.25)

(defn run-gutter/register
  "Register a line predicate `(fn [trimmed] bool)` that marks runnable entry
   points in buffers of `lang`."
  [lang pred]
  (put *run-gutter-matchers* lang pred))

(defn run-gutter/register-handler
  "Register a custom runnable matcher and click handler for `lang`.
   `pred` is `(fn [trimmed lines idx] truthy)` — any truthy return value is
   passed to `handler` as `(handler buf-id line match-val)` on gutter click."
  [lang pred handler &opt glyph]
  (def list (or (get *run-gutter-handlers* lang) @[]))
  (array/push list {:pred pred :handler handler :glyph (or glyph "▶")})
  (put *run-gutter-handlers* lang list))

(defn- has-any-prefix? [s prefixes]
  (var hit false)
  (each p prefixes
    (when (string/has-prefix? p s)
      (set hit true)
      (break)))
  hit)

(defn- c-like-main? [s]
  (and (not (string/has-prefix? "//" s))
       (not (string/has-prefix? "/*" s))
       (or (string/has-prefix? "int main(" s)
           (string/has-prefix? "int main (" s)
           (string/has-prefix? "void main(" s)
           (string/has-prefix? "auto main(" s)
           (string/has-prefix? "signed main(" s))))

# Default per-language main entry-point matchers.
(run-gutter/register "rust"
  (fn [s] (has-any-prefix? s ["fn main(" "pub fn main(" "async fn main(" "pub async fn main("])))
(run-gutter/register "go"
  (fn [s] (string/has-prefix? "func main(" s)))
(run-gutter/register "c" c-like-main?)
(run-gutter/register "cpp" c-like-main?)
(run-gutter/register "zig"
  (fn [s] (has-any-prefix? s ["pub fn main(" "fn main("])))
(run-gutter/register "java"
  (fn [s] (and (not (string/has-prefix? "//" s))
               (or (not (nil? (string/find "void main(" s)))
                   (not (nil? (string/find "void main (" s)))))))
(run-gutter/register "kotlin"
  (fn [s] (has-any-prefix? s ["fun main(" "suspend fun main("])))
(run-gutter/register "scala"
  (fn [s] (or (string/has-prefix? "def main(" s)
              (string/has-prefix? "@main def " s))))
(run-gutter/register "dart"
  (fn [s] (has-any-prefix? s ["void main(" "Future<void> main(" "main("])))
(run-gutter/register "python"
  (fn [s] (or (string/has-prefix? "if __name__ == \"__main__\":" s)
              (string/has-prefix? "if __name__ == '__main__':" s))))
(run-gutter/register "swift"
  (fn [s] (= s "@main")))
(run-gutter/register "haskell"
  (fn [s] (or (string/has-prefix? "main :: IO" s)
              (string/has-prefix? "main =" s))))
(run-gutter/register "nim"
  (fn [s] (string/has-prefix? "when isMainModule:" s)))
(run-gutter/register "elixir"
  (fn [s] (string/has-prefix? "def main(" s)))
(run-gutter/register "clojure"
  (fn [s] (string/has-prefix? "(defn -main" s)))
(run-gutter/register "janet"
  (fn [s] (string/has-prefix? "(defn main" s)))
(run-gutter/register "groovy"
  (fn [s] (not (nil? (string/find "static void main(" s)))))

# Clickable ▶ gutter on HTTP request lines (`GET https://...`, `POST ...`).
(run-gutter/register-handler "http"
  (fn [s _lines _idx]
    (has-any-prefix? s ["GET " "POST " "PUT " "PATCH " "DELETE " "HEAD " "OPTIONS "]))
  (fn [buf-id line _m]
    (buffer/set-cursor buf-id (buffer/line-start-offset buf-id line))
    (editor/run-command "http-run-at-cursor")))

(defn- mode->lang [mode]
  (when (and mode (string? mode))
    (if (string/has-suffix? "-mode" mode)
      (string/slice mode 0 (- (length mode) 5))
      mode)))

(defn- skip-root-kind? [buf-id]
  (def path (try (buffer/path buf-id) ([_] nil)))
  (when (and path (> (length path) 0))
    (def rk (project/root-kind path))
    (or (= rk :excluded) (= rk :generated))))

(defn run-gutter/refresh [buf-id]
  (when (and buf-id (number? buf-id))
    (put *run-gutter-last-scan* buf-id (os/clock))
    (def mode (try (buffer/major-mode buf-id) ([_] nil)))
    (def lang (mode->lang mode))
    (def pred (when lang (get *run-gutter-matchers* lang)))
    (def handlers (when lang (get *run-gutter-handlers* lang)))
    (if (or (skip-root-kind? buf-id)
            (and (nil? pred) (or (nil? handlers) (empty? handlers))))
      (do
        (put *run-gutter-lines* buf-id nil)
        (gutter/provider-update ":run-gutter" buf-id @[]))
      (do
        (def blen (try (buffer/len buf-id) ([_] 0)))
        (def scan-len (min blen 200000))
        (def text (if (> scan-len 0)
                    (try (buffer/slice buf-id 0 scan-len) ([_] ""))
                    ""))
        (def lines (string/split "\n" text))
        (def cells @[])
        (def hit-set @{})
        (for i 0 (length lines)
          (def trimmed (string/trim (get lines i)))
          (when (> (length trimmed) 0)
            (var matched false)
            (when handlers
              (each spec handlers
                (when-let [m ((get spec :pred) trimmed lines i)]
                  (put hit-set i {:handler (get spec :handler) :match m})
                  (array/push cells {:line i :text (get spec :glyph "▶") :face "gutter-run"})
                  (set matched true)
                  (break))))
            (when (and (not matched) pred (pred trimmed))
              (put hit-set i true)
              (array/push cells {:line i :text "▶" :face "gutter-run"}))))
        (put *run-gutter-lines* buf-id hit-set)
        (gutter/provider-update ":run-gutter" buf-id cells)))))

(defn run-gutter/run-at-or-above
  "Run the nearest registered runnable handler at or above the cursor in `buf-id`.
   Returns true if a handler ran, false otherwise."
  [buf-id]
  (when (and buf-id (number? buf-id))
    (unless (get *run-gutter-lines* buf-id)
      (run-gutter/refresh buf-id))
    (def hits (get *run-gutter-lines* buf-id))
    (def cur-line (buffer/line-of buf-id (or (buffer/cursor buf-id) 0)))
    (var best-line -1)
    (var best-entry nil)
    (when hits
      (eachp [ln entry] hits
        (when (and (<= ln cur-line) (> ln best-line)
                   (dictionary? entry) (get entry :handler))
          (set best-line ln)
          (set best-entry entry))))
    (if best-entry
      (do ((get best-entry :handler) buf-id best-line (get best-entry :match)) true)
      false)))

(defn- parse-buf-id [val]
  (cond
    (number? val) val
    (string? val) (scan-number val)
    nil))

(each ev ["buffer-created" "major-mode-changed" "buffer-after-save"]
  (event/on ev
    (fn [data]
      (when-let [buf-id (parse-buf-id (or (get data :buffer-id) (get data :buffer)))]
        (run-gutter/refresh buf-id)))))

(event/on "buffer-changed"
  (fn [data]
    (when-let [buf-id (parse-buf-id (or (get data :buffer-id) (get data :buffer)))]
      (def last-t (get *run-gutter-last-scan* buf-id -1))
      (when (>= (- (os/clock) last-t) *run-gutter-debounce-s*)
        (run-gutter/refresh buf-id)))))

(event/on "gutter-clicked"
  (fn [data]
    (when (= (get data :column) ":run-gutter")
      (def buf-id (parse-buf-id (get data :buf)))
      (def line (parse-buf-id (get data :line)))
      (when-let [entry (and buf-id line (get-in *run-gutter-lines* [buf-id line]))]
        (if (and (dictionary? entry) (get entry :handler))
          ((get entry :handler) buf-id line (get entry :match))
          (do
            (def err (try (do (command/run "run-config" "name" "run") nil) ([e] e)))
            (when err
              (try (command/run "run-config") ([_] nil)))))))))
