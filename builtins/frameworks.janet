# Framework detection, dynamic target discovery, and monorepo sub-project commands.

(defn frameworks/sync-targets
  "Discover runnable scripts/targets in `root` (or the active project) and
   register any that do not already exist as run configurations."
  [&opt root]
  (def targets (project/discover-targets root))
  (var added 0)
  (each t targets
    (def name (get t :name ""))
    (when (and (> (length name) 0) (nil? (run-config/get name)))
      (run-config/register
        name
        (get t :command "")
        (get t :args @[])
        (get t :cwd))
      (++ added)))
  added)

(command/define "project-detect-frameworks"
  (fn [&]
    (def found (project/detect-frameworks))
    (if (empty? found)
      (editor/log-message "Frameworks: none detected")
      (editor/log-message
        (string "Frameworks: "
                (string/join (map |(get $ :name) found) ", "))))))

(command/define "project-discover-targets"
  (fn [&]
    (def added (frameworks/sync-targets))
    (editor/log-message
      (string "Discovered " added " new run target(s)"))))

(command/define "project-subprojects"
  (fn [&]
    (def subs (project/subprojects))
    (if (empty? subs)
      (editor/log-message "Workspace: no monorepo sub-projects detected")
      (do
        (def lines
          (map (fn [s]
                 (def lang (or (get s :language) "unknown"))
                 (def fws (get s :frameworks @[]))
                 (if (empty? fws)
                   (string (get s :path) " (" lang ")")
                   (string (get s :path) " (" lang ": " (string/join fws ", ") ")")))
               subs))
        (editor/log-message (string "Sub-projects: " (string/join lines "; ")))))))

(event/on "project-opened"
  (fn [data]
    (unless (= (option/get "auto-discover-targets") "false")
      (frameworks/sync-targets (get data :root)))))
