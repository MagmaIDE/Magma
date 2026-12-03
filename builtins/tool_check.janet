# Language toolchain & LSP availability checker and downloader.
#
# Pure inspection (`tools/check-*`) reports what is installed, in-flight,
# or missing (and whether a manifest :install pin is available) for each
# language's LSP server and registered toolchains.  `tools/ensure-*`
# downloads missing pinned tools on demand (or posts offers in :offer mode).

(defn- lsp-default-bin [spec ispec]
  (or (when ispec (get ispec :bin))
      (when-let [cmd (when spec (get spec :command))]
        (last (string/split "/" cmd)))))

(defn tools/check-lsp
  "Check whether `lang`'s LSP server is installed, in-flight, or missing."
  [lang]
  (def spec (get *lang-lsp-specs* lang))
  (def opt (option/get (string lang "-lsp-command")))
  (def has-opt (and opt (> (length opt) 0)))
  (if (and (nil? spec) (not has-opt))
    {:language lang :kind "lsp" :name nil :status :none
     :source nil :path nil :installable false :install nil}
    (do
      (def ispec (when spec (install/resolve-spec (get spec :install))))
      (def default-bin (lsp-default-bin spec ispec))
      (def custom-override (and has-opt (not= opt default-bin)))
      (def name (or (when custom-override opt) default-bin (when spec (get spec :name)) opt))
      (def base {:language lang :kind "lsp" :name name
                 :installable (and (not custom-override) (truthy? ispec))
                 :install (when (not custom-override) ispec)})
      (cond
        (and spec (install/uses-janet-script? lang spec))
        (merge base {:status :installed :source :janet-script
                     :path (install/bundled-janet-script spec)})

        custom-override
        (if-let [p (toolchain/find-extended opt)]
          (merge base {:status :installed :source :override :path p})
          (merge base {:status :missing :source nil :path nil}))

        (and spec (install/bundled (get spec :plugin-root) (get spec :command)))
        (merge base {:status :installed :source :bundled
                     :path (install/bundled (get spec :plugin-root) (get spec :command))})

        (and name (install/find "servers" lang name))
        (merge base {:status :installed :source :managed
                     :path (install/find "servers" lang name)})

        (and name (toolchain/find-extended name))
        (merge base {:status :installed :source :system
                     :path (toolchain/find-extended name)})

        (install/in-flight? (string "servers/" lang))
        (merge base {:status :in-flight :source nil :path nil})

        (merge base {:status :missing :source nil :path nil})))))

(defn- primary-toolchain-bin [tc]
  (def actions (get tc :actions @[]))
  (def preferred ["build" "run" "test"])
  (var found nil)
  (each pref preferred
    (when (nil? found)
      (when-let [a (find |(= (get $ :name) pref) actions)]
        (set found (get a :program)))))
  (or found (when (> (length actions) 0) (get-in actions [0 :program]))))

(defn tools/check-toolchains
  "Check every registered toolchain for `lang`."
  [lang]
  (def results @[])
  (each tc (toolchain/registered)
    (when (= lang (get tc :language))
      (def id (get tc :id))
      (def ispec (install/resolve-spec (get tc :install)))
      (def bin (or (when ispec (get ispec :bin)) (primary-toolchain-bin tc)))
      (def base {:language lang :kind "toolchain" :id id :name bin
                 :installable (truthy? ispec) :install ispec})
      (def entry
        (cond
          (and bin (install/find "toolchains" id bin))
          (merge base {:status :installed :source :managed
                       :path (install/find "toolchains" id bin)})

          (and bin (toolchain/find-extended bin))
          (merge base {:status :installed :source :system
                       :path (toolchain/find-extended bin)})

          (install/in-flight? (string "toolchains/" id))
          (merge base {:status :in-flight :source nil :path nil})

          (merge base {:status :missing :source nil :path nil})))
      (array/push results entry)))
  results)

(defn tools/check-language
  "Check both LSP and toolchains for `lang`."
  [lang]
  {:language lang
   :lsp (tools/check-lsp lang)
   :toolchains (tools/check-toolchains lang)})

(defn tools/known-languages
  "Sorted list of all languages with a registered LSP spec or toolchain."
  []
  (def seen @{})
  (each lang (keys *lang-lsp-specs*) (put seen lang true))
  (each tc (toolchain/registered)
    (when-let [l (get tc :language)] (put seen l true)))
  (def langs (keys seen))
  (sort langs)
  langs)

(defn tools/check-all
  "Check LSP and toolchains for every known language."
  []
  (map tools/check-language (tools/known-languages)))

(defn- acquire-missing [slot id label ispec mode started offered]
  (if (= mode :offer)
    (when (install/offers?)
      (install/offer-fetch slot id label ispec)
      (array/push offered label))
    (when (install/fetch! slot id label ispec)
      (array/push started label))))

(defn tools/ensure-language
  "Ensure `lang`'s LSP and toolchains are installed.  Missing items with
   an :install pin are downloaded immediately (`mode` :download, default)
   or offered (`mode` :offer)."
  [lang &opt mode]
  (default mode :download)
  (def report (tools/check-language lang))
  (def started @[])
  (def offered @[])
  (def unavailable @[])
  (def lsp (get report :lsp))
  (when (= (get lsp :status) :missing)
    (if-let [ispec (get lsp :install)]
      (acquire-missing "servers" lang (or (get lsp :name) lang) ispec mode started offered)
      (array/push unavailable (or (get lsp :name) (string lang " lsp")))))
  (each tc (get report :toolchains)
    (when (= (get tc :status) :missing)
      (def id (get tc :id))
      (def bin (or (get tc :name) id))
      (if-let [ispec (get tc :install)]
        (acquire-missing "toolchains" id (string id " (" bin ")") ispec mode started offered)
        (array/push unavailable (string id " (" bin ")")))))
  (merge report {:started started :offered offered :unavailable unavailable}))

(defn tools/ensure-all
  "Ensure LSP and toolchains are installed for every known language."
  [&opt mode]
  (map |(tools/ensure-language $ mode) (tools/known-languages)))

(defn- current-buffer-language []
  (when-let [buf (buffer/current)]
    (when-let [path (buffer/path buf)]
      (language-for-path path))))

(defn- format-status-item [label item]
  (def st (get item :status))
  (case st
    :installed (string label ":ok(" (get item :source) ")")
    :in-flight (string label ":downloading")
    :missing (string label ":missing" (if (get item :installable) "(downloadable)" ""))
    nil))

(defn- format-language-report [rep]
  (def parts @[])
  (when-let [s (format-status-item (string "lsp:" (or (get-in rep [:lsp :name]) "?")) (get rep :lsp))]
    (array/push parts s))
  (each tc (get rep :toolchains)
    (when-let [s (format-status-item (string "tc:" (or (get tc :name) (get tc :id))) tc)]
      (array/push parts s)))
  (string (get rep :language) " [" (string/join parts ", ") "]"))

(command/define "check-language-tools"
  (fn [& args]
    (def arg (when (> (length args) 0) (string/trim (string (in args 0)))))
    (def target (if (and arg (> (length arg) 0)) arg (current-buffer-language)))
    (if (or (nil? target) (= target "all"))
      (let [reps (tools/check-all)]
        (editor/echo (if (empty? reps)
                       "No languages registered"
                       (string/join (map format-language-report reps) " | "))))
      (editor/echo (format-language-report (tools/check-language target))))))

(command/define "install-language-tools"
  (fn [& args]
    (def arg (when (> (length args) 0) (string/trim (string (in args 0)))))
    (def target (if (and arg (> (length arg) 0)) arg (current-buffer-language)))
    (def reps (if (or (nil? target) (= target "all"))
                (tools/ensure-all :download)
                @[(tools/ensure-language target :download)]))
    (def started (mapcat |(get $ :started) reps))
    (def unavail (mapcat |(get $ :unavailable) reps))
    (cond
      (> (length started) 0)
      (editor/echo (string "Downloading: " (string/join started ", ")
                           (if (> (length unavail) 0)
                             (string " (no download pin: " (string/join unavail ", ") ")")
                             "")))
      (> (length unavail) 0)
      (editor/echo (string "Missing tools without download pin: " (string/join unavail ", ")) "warn")
      (editor/echo "All language toolchains and LSPs are installed"))))
