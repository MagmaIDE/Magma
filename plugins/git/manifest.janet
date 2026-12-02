# Git plugin — VCS diff gutter signs.
(plugin/define
  {:name "git"
   :version "0.1.0"
   :entry "main.janet"
   :description "Git diff gutter signs on file save"
   :tags ["git" "vcs" "gutter"]
   :core true
   :capabilities [:process-execution :editor-access]})
