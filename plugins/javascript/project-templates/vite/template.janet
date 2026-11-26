(template/define
  {:id "javascript.vite"
   :name "Vite Application"
   :description "A vanilla-JS Vite app: dev server, production build, preview, and node:test suite run through npm scripts."
   :category "application"
   :language "javascript"
   :source "."
   :toolchain "javascript.node"
   :variables {:vite_version {:type "choice"
                              :default "6.1.0"
                              :choices ["5.4.0" "6.1.0" "7.0.0"]
                              :description "Vite devDependency version"}
               :source_dir {:type "text"
                            :default "src"
                            :description "Directory holding the app sources"}}})
