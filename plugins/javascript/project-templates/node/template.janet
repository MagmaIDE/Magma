(template/define
  {:id "javascript.node"
   :name "Node.js Application"
   :description "A Node.js JavaScript project with npm start and test scripts."
   :category "application"
   :language "javascript"
   :source "."
   :toolchain "javascript.node"
   :variables {:module_type {:type "choice"
                             :default "module"
                             :choices ["module" "commonjs"]
                             :description "Node.js module system in package.json"}}})
