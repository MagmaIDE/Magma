# Slint language plugin — Slint UI markup.
#
# One plugin owns everything about Slint: highlighting, completion, LSP,
# formatting, snippets, and the preview surface (rendered screenshots in
# the editor pane and a live external viewer).
(plugin/define
  {:name "slint"
   :version "0.1.0"
   :entry "main.janet"
   :description "Slint UI markup: highlighting, slint-lsp, formatting, and previews"
   :tags ["ui" "gui" "slint"]
   :languages ["slint"]
   :extensions {"slint" ["slint"]}
   :lsp {"slint" {:markers ["slint-project.json"] :single-file true}}
   :capabilities [:process-execution :editor-access]})
