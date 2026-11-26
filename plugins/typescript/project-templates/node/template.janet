(template/define
  {:id "typescript.node"
   :name "TypeScript Application"
   :description "A Node.js TypeScript project with tsconfig.json, npm build/start/test scripts, and node:test wired up."
   :category "application"
   :language "typescript"
   :source "."
   :toolchain "typescript.node"
   :variables {:strict {:type "boolean"
                        :default "true"
                        :description "Enable strict type-checking in tsconfig.json"}
               :module_type {:type "choice"
                             :default "module"
                             :choices ["module" "commonjs"]
                             :description "Node.js module system in package.json"}
               :target {:type "choice"
                        :default "ES2022"
                        :choices ["ES2020" "ES2022" "ES2024"]
                        :description "ECMAScript target for tsc"}}})
