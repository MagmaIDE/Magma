# TypeScript language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about TypeScript: highlighting, completion, LSP,
# major mode, formatting, debugging, toolchains, and project templates.
(plugin/define
  {:name "typescript"
   :version "0.3.0"
   :entry "main.janet"
   :languages ["typescript"]
   :extensions {"typescript" ["ts" "tsx" "mts" "cts"]}
   :lsp {"typescript" {:markers ["tsconfig.json" "jsconfig.json" "package.json"]
                       :single-file true
                       :server-key "tsserver"
                       :args ["--stdio"]}}
   :toolchains [{:id "typescript.pnpm"
                 :language "typescript"
                 :detect ["pnpm-lock.yaml"]
                 :debug {:adapter "js-debug-adapter"}
                 :lifecycle ["install" "check" "build" "test" "run" "lint" "format"]
                 :actions {"install" {:program "pnpm" :args ["install"]}
                           "check"   {:program "pnpm" :args ["exec" "tsc" "--noEmit"]}
                           "build"   {:program "pnpm" :args ["run" "build"]}
                           "test"    {:program "pnpm" :args ["test"] :debuggable true}
                           "run"     {:program "pnpm" :args ["start"] :debuggable true}
                           "lint"    {:program "pnpm" :args ["run" "lint"]}
                           "format"  {:program "pnpm" :args ["exec" "prettier" "--write" "."]}}
                 :options [{:key "node-env" :label "NODE_ENV" :description "Runtime environment mode" :kind "enum" :default "default" :choices ["default" "development" "production" "test"] :omit-default true :apply {:env "NODE_ENV"} :actions ["build" "test" "run"]}
                           {:key "node-options" :label "NODE_OPTIONS" :description "Node.js CLI flags (e.g. --max-old-space-size=4096)" :kind "str" :apply {:env "NODE_OPTIONS"} :actions ["build" "test" "run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to pnpm" :kind "str" :apply :split-args}]}
                {:id "typescript.node"
                 :language "typescript"
                 :detect ["tsconfig.json" "package.json"]
                 :debug {:adapter "js-debug-adapter"}
                 :lifecycle ["install" "check" "build" "test" "run" "lint" "format"]
                 :actions {"install" {:program "npm" :args ["install"]}
                           "check"   {:program "npx" :args ["tsc" "--noEmit"]}
                           "build"   {:program "npm" :args ["run" "build"]}
                           "test"    {:program "npm" :args ["test"] :debuggable true}
                           "run"     {:program "npm" :args ["start"] :debuggable true}
                           "lint"    {:program "npm" :args ["run" "lint"]}
                           "format"  {:program "npx" :args ["prettier" "--write" "."]}}
                 :options [{:key "node-env" :label "NODE_ENV" :description "Runtime environment mode" :kind "enum" :default "default" :choices ["default" "development" "production" "test"] :omit-default true :apply {:env "NODE_ENV"} :actions ["build" "test" "run"]}
                           {:key "node-options" :label "NODE_OPTIONS" :description "Node.js CLI flags (e.g. --max-old-space-size=4096)" :kind "str" :apply {:env "NODE_OPTIONS"} :actions ["build" "test" "run"]}
                           {:key "extra-args" :label "Extra arguments" :description "Additional arguments passed to npm" :kind "str" :apply :split-args}]}]
   :capabilities [:process-execution :editor-access]})
