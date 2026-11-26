(template/define
  {:id "dart.package"
   :name "Dart Package"
   :description "A reusable Dart library with lib/ code, package:test suite, and lints enabled."
   :category "library"
   :language "dart"
   :source "."
   :toolchain "dart.pub"
   :variables {:sdk_version {:type "choice"
                             :default "3.6"
                             :choices ["3.5" "3.6" "3.7" "3.8"]
                             :description "Minimum Dart SDK constraint"}}})
