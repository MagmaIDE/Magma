# Janet LSP entry point — runs on Magma's bundled Janet VM (`magma --janet`).

(import ./server)

(defn- dirname [path]
  (def norm (string/replace-all "\\" "/" (or path "")))
  (var last-slash nil)
  (for i 0 (length norm)
    (when (= (in norm i) (chr "/")) (set last-slash i)))
  (if last-slash (string/slice norm 0 last-slash) "."))

(def- script-path (or (get (dyn :args) 0) (dyn :current-file) "."))
(server/run (dirname script-path))
