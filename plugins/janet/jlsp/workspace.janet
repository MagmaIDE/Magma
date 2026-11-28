# Workspace indexer and Janet (import)/(use) module resolver.

(import ./reader)
(import ./symbols)

(def- skip-dirs
  {".git" true "target" true "node_modules" true ".codegraph" true
   "vendor" true "build" true ".magma" true})

(defn- file-exists? [path]
  (truthy? (try (os/stat path) ([_] nil))))

(defn- dir? [path]
  (= (try (get (os/stat path) :mode) ([_] nil)) :directory))

(defn dirname [path]
  (def norm (string/replace-all "\\" "/" (or path "")))
  (var idx nil)
  (for i 0 (length norm)
    (when (= (in norm i) (chr "/")) (set idx i)))
  (if idx (string/slice norm 0 idx) "."))

(defn- normalize-path [path]
  (def parts (string/split "/" (string/replace-all "\\" "/" path)))
  (def out @[])
  (each p parts
    (cond
      (or (= p "") (= p ".")) nil
      (= p "..") (when (> (length out) 0) (array/pop out))
      (array/push out p)))
  (def prefix (if (string/has-prefix? "/" path) "/" ""))
  (string prefix (string/join out "/")))

(defn path->uri [path]
  (string "file://" (string/replace-all " " "%20" (string/replace-all "\\" "/" path))))

(defn make-workspace [root]
  @{:root root
    :source-paths @["." "src" "lib"]
    :files @{} # path -> {:defs :uri :forms}
    :indexed false})

(defn- index-file! [ws path &opt text-override]
  (try
    (let [src (or text-override (slurp path))
          parsed (reader/parse-source src)
          defs (symbols/extract-defs (parsed :forms))]
      (put (ws :files) path @{:path path :uri (path->uri path) :defs defs :forms (parsed :forms)}))
    ([_] nil)))

(defn update-open-file! [ws path uri defs forms]
  (when path
    (put (ws :files) path @{:path path :uri uri :defs defs :forms forms})))

(defn- parse-project-janet! [ws]
  (when-let [root (ws :root)]
    (def ppath (string root "/project.janet"))
    (when (file-exists? ppath)
      (try
        (let [parsed (reader/parse-source (slurp ppath))]
          (each f (parsed :forms)
            (when (= (f :kind) :list)
              (def ch (get f :children @[]))
              (for i 1 (length ch)
                (when (and (= ((in ch i) :kind) :kwd)
                           (= ((in ch i) :value) ":source")
                           (< (+ i 1) (length ch)))
                  (def val (in ch (+ i 1)))
                  (each item (if (= (val :kind) :str) @[val] (get val :children @[]))
                    (when (= (item :kind) :str)
                      (array/push (ws :source-paths) (item :value)))))))))
        ([_] nil)))))

(defn- walk-dir [ws dir limit]
  (when (and (< (length (ws :files)) limit) (dir? dir))
    (each name (try (os/dir dir) ([_] @[]))
      (when (>= (length (ws :files)) limit) (break))
      (unless (get skip-dirs name)
        (def full (string dir "/" name))
        (cond
          (dir? full) (walk-dir ws full limit)
          (string/has-suffix? ".janet" name) (index-file! ws full))))))

(defn index-workspace!
  "Index project.janet and up to 500 workspace .janet files."
  [ws]
  (unless (ws :indexed)
    (put ws :indexed true)
    (parse-project-janet! ws)
    (when (ws :root)
      (walk-dir ws (ws :root) 500))))

(defn resolve-import-path
  "Resolve a Janet import spec relative to `from-path` or workspace source paths."
  [ws from-path spec]
  (def base-dir (if from-path (dirname from-path) (or (ws :root) ".")))
  (def candidates @[])
  (defn push-cand [p]
    (def norm (normalize-path p))
    (array/push candidates (string norm ".janet"))
    (array/push candidates (string norm "/init.janet")))
  (cond
    (or (string/has-prefix? "./" spec) (string/has-prefix? "../" spec))
    (push-cand (string base-dir "/" spec))
    (string/has-prefix? "/" spec)
    (when (ws :root) (push-cand (string (ws :root) spec)))
    (do
      (when (ws :root)
        (each sp (ws :source-paths)
          (push-cand (string (ws :root) "/" sp "/" spec)))
        (push-cand (string (ws :root) "/jpm_tree/lib/" spec)))
      (when-let [jp (os/getenv "JANET_PATH")]
        (push-cand (string jp "/" spec)))))
  (find file-exists? candidates))

(defn- default-prefix [spec]
  (def clean (string/trimr spec "/"))
  (def parts (string/split "/" clean))
  (string (last parts) "/"))

(defn resolve-imports
  "Return a table of imported-name -> {:name :uri :def :detail :doc :comp-kind :source-path}."
  [ws from-path imports]
  (def out @{})
  (each imp imports
    (when-let [target (resolve-import-path ws from-path (imp :spec))]
      (unless (get (ws :files) target)
        (index-file! ws target))
      (when-let [finfo (get (ws :files) target)]
        (def pfx
          (cond
            (imp :use?) ""
            (not (nil? (imp :prefix))) (imp :prefix)
            (imp :as) (string (imp :as) "/")
            (default-prefix (imp :spec))))
        (def only (when (imp :only) (tabseq [n :in (imp :only)] n true)))
        (def except (when (imp :except) (tabseq [n :in (imp :except)] n true)))
        (each d (finfo :defs)
          (unless (d :private)
            (def raw-name (d :name))
            (when (and (or (nil? only) (get only raw-name))
                       (not (and except (get except raw-name))))
              (def full-name (string pfx raw-name))
              (put out full-name
                   {:name full-name
                    :raw-name raw-name
                    :uri (finfo :uri)
                    :source-path target
                    :def d
                    :kind (d :kind)
                    :comp-kind (d :comp-kind)
                    :detail (d :detail)
                    :doc (d :doc)
                    :name-start (d :name-start)
                    :name-end (d :name-end)})))))))
  out)
