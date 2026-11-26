(template/define
  {:id "typescript.node"
   :name "TypeScript Application"
   :description "A Node.js TypeScript project with tsconfig.json and build scripts."
   :category "application"
   :language "typescript"
   :source "."
   :variables {:strict {:type "boolean"
                        :default "true"
                        :description "Enable strict type-checking in tsconfig.json"}}})
