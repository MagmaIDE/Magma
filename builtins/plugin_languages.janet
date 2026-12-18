# Project language coverage — offer every language the project contains.
#
# The tasks-detected offer covers the project's primary build language
# only (Cargo → rust).  A Rust project's TOML, Markdown, Python, or shell
# files would otherwise stay in fundamental-mode with no language server:
# their plugins are discovered (extensions and LSP specs register at
# discovery) but never loaded.  Two triggers close the gap:
#   file-indexed     the finished project walk is scanned for every
#                    language present; one offer enables them all
#   buffer-created   a file whose language plugin is not loaded asks for
#                    that plugin (files outside the walk, early opens)
# Both go through the offer queue, so nothing loads without a yes, and
# install/offer-enable's memory keeps a plugin from being asked twice.

# Upper bound on files examined per walk — the language set settles long
# before this on any real tree.
(def- scan-limit 50000)

(defn plugin/language-of-path
  "The language id `path` maps to through the mode registry, or nil."
  [path]
  (when-let [mode (mode-for-path path)]
    (when (string/has-suffix? "-mode" mode)
      (string/slice mode 0 (- (length mode) 5)))))

(defn plugin/project-languages
  "Languages present in `files`, as a table of language → file count."
  [files]
  (def found @{})
  (var n 0)
  (each f files
    (when (>= n scan-limit) (break))
    (++ n)
    (when-let [lang (plugin/language-of-path f)]
      (put found lang (+ 1 (get found lang 0)))))
  found)

(defn- disabled-names []
  (string/split "," (or (option/get "plugins-disabled") "")))

(defn plugin/candidates-for-languages
  "Unloaded, not disabled, never-offered plugins serving any of `langs`,
   each once, as {:name … :languages [served langs]} in first-seen order."
  [langs]
  (def disabled (disabled-names))
  (def by-name @{})
  (def order @[])
  (each lang langs
    (unless (some |(and (get $ :loaded) (has-value? (get $ :languages @[]) lang))
                  (plugin/list))
      (when-let [p (find |(and (not (get $ :loaded))
                               (has-value? (get $ :languages @[]) lang))
                         (plugin/list))]
        (def name (get p :name))
        (unless (or (has-value? disabled name)
                    (get *offered* (string "plugin/" name)))
          (unless (get by-name name)
            (put by-name name @[])
            (array/push order name))
          (array/push (get by-name name) lang)))))
  (map |{:name $ :languages (get by-name $)} order))

(defn- offer-project-languages [candidates]
  (def names (map |(get $ :name) candidates))
  (def langs (mapcat |(get $ :languages) candidates))
  (each n names
    (put *offered* (string "plugin/" n) {:state :pending}))
  (offer/post "plugin" (string/join names ",")
              "Enable language support?"
              (string "This project also contains " (string/join langs ", ")
                      " files. Enable highlighting, language servers, and"
                      " run tasks for them?")))

(event/on "file-indexed"
  (fn [_]
    (def langs (keys (plugin/project-languages (project/files))))
    (sort langs)
    (def candidates (plugin/candidates-for-languages langs))
    (unless (empty? candidates)
      (offer-project-languages candidates))))

(event/on "buffer-created"
  (fn [data]
    (when-let [lang (plugin/language-of-path (get data :path ""))]
      (def disabled (disabled-names))
      (unless (some |(and (get $ :loaded) (has-value? (get $ :languages @[]) lang))
                    (plugin/list))
        (when-let [p (find |(and (not (get $ :loaded))
                                 (has-value? (get $ :languages @[]) lang))
                           (plugin/list))]
          (def name (get p :name))
          (unless (has-value? disabled name)
            (when (= :ok (plugin/enable name))
              (editor/log-message (string "[plugin] auto-enabled: " name))
              (plugin/relight-buffers))))))))
