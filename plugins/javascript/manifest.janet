# JavaScript language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about JavaScript: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "javascript"
   :version "0.2.0"
   :entry "main.janet"
   :languages ["javascript"]
   :extensions {"javascript" ["js" "jsx" "mjs" "cjs"]}
   :lsp {"javascript" {:markers ["package.json" "jsconfig.json"]
                       :single-file true
                       :server-key "tsserver"
                       :args ["--stdio"]}}
   :toolchains [{:id "javascript.pnpm"
                 :language "javascript"
                 :detect ["pnpm-lock.yaml"]
                 :debug {:adapter "js-debug-adapter"}
                 :lifecycle ["install" "build" "test" "run" "lint" "format"]
                 :actions {"install" {:program "pnpm" :args ["install"]}
                           "build"   {:program "pnpm" :args ["run" "build"]}
                           "test"    {:program "pnpm" :args ["test"] :debuggable true}
                           "run"     {:program "pnpm" :args ["start"] :debuggable true}
                           "lint"    {:program "pnpm" :args ["run" "lint"]}
                           "format"  {:program "pnpm" :args ["exec" "prettier" "--write" "."]}}
                 :options [{:key "node-env" :label "NODE_ENV" :description "Runtime environment mode" :kind "enum" :default "default" :choices ["default" "development" "production" "test"] :omit-default true :apply {:env "NODE_ENV"} :actions ["build" "test" "run"]}
                           {:key "node-options" :label "NODE_OPTIONS" :description "Node.js CLI flags (e.g. --max-old-space-size=4096)" :kind "str" :apply {:env "NODE_OPTIONS"} :actions ["build" "test" "run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to pnpm" :kind "str" :apply :split-args}]}
                {:id "javascript.node"
                 :language "javascript"
                 :detect ["package.json"]
                 :debug {:adapter "js-debug-adapter"}
                 :lifecycle ["install" "build" "test" "run" "lint" "format"]
                 :actions {"install" {:program "npm" :args ["install"]}
                           "build"   {:program "npm" :args ["run" "build"]}
                           "test"    {:program "npm" :args ["test"] :debuggable true}
                           "run"     {:program "npm" :args ["start"] :debuggable true}
                           "lint"    {:program "npm" :args ["run" "lint"]}
                           "format"  {:program "npx" :args ["prettier" "--write" "."]}}
                 :options [{:key "node-env" :label "NODE_ENV" :description "Runtime environment mode" :kind "enum" :default "default" :choices ["default" "development" "production" "test"] :omit-default true :apply {:env "NODE_ENV"} :actions ["build" "test" "run"]}
                           {:key "node-options" :label "NODE_OPTIONS" :description "Node.js CLI flags (e.g. --max-old-space-size=4096)" :kind "str" :apply {:env "NODE_OPTIONS"} :actions ["build" "test" "run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to npm" :kind "str" :apply :split-args}]}]
   :capabilities [:process-execution :editor-access]})
