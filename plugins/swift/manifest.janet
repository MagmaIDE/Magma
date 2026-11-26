# Swift language plugin — IntelliJ-style bundle.
#
# One plugin owns everything about swift: highlighting, completion,
# major mode and formatting.
(plugin/define
  {:name "swift"
   :version "0.1.0"
   :entry "main.janet"
   :languages ["swift"]
   :extensions {"swift" ["swift"]}
   :lsp {"swift" {:markers ["Package.swift"]}}
   :toolchain {:id "swift.package"
               :language "swift"
               :detect ["Package.swift"]
               :debug {:adapter "lldb-dap"}
               :actions {"build" {:program "swift" :args ["build"]}
                         "test"  {:program "swift" :args ["test"]}
                         "run"   {:program "swift" :args ["run"] :debuggable true}
                         "clean" {:program "swift" :args ["package" "clean"]}}}
   :capabilities [:process-execution :editor-access]})
