(template/define
  {:id "swift.library"
   :name "Swift Library (SwiftPM)"
   :description "A Swift Package Manager library with an XCTest suite and swift build/test wired up. Use underscores in the name if you plan to import it as a module."
   :category "library"
   :language "swift"
   :source "."
   :toolchain "swift.package"
   :variables {:swift_version {:type "choice"
                               :default "6.0"
                               :choices ["5.10" "6.0" "6.1"]
                               :description "Swift tools-version and language mode"}}})
