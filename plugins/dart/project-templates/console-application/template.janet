(template/define
  {:id "dart.console"
   :name "Dart Console Application"
   :description "A Dart command-line application with bin/ entry point, lib/ code, package:test suite, and lints enabled."
   :category "application"
   :language "dart"
   :source "."
   :toolchain "dart.pub"
   :variables {:sdk_version {:type "choice"
                             :default "3.6"
                             :choices ["3.5" "3.6" "3.7" "3.8"]
                             :description "Minimum Dart SDK constraint"}}})
