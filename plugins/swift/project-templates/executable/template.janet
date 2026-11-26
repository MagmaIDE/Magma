(template/define
  {:id "swift.executable"
   :name "Swift Executable (SwiftPM)"
   :description "A Swift Package Manager executable with swift build, test, and run wired up. Use underscores in the name if you plan to import it as a module."
   :category "application"
   :language "swift"
   :source "."
   :toolchain "swift.package"
   :variables {:swift_version {:type "choice"
                               :default "6.0"
                               :choices ["5.10" "6.0" "6.1"]
                               :description "Swift tools-version and language mode"}}})
