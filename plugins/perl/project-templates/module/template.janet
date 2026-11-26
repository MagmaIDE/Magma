(template/define
  {:id "perl.module"
   :name "Perl Module (ExtUtils::MakeMaker)"
   :description "A CPAN-style Perl distribution: Makefile.PL, lib/ module, prove test suite. Use a single-level module name without :: separators."
   :category "library"
   :language "perl"
   :source "."
   :toolchain "perl.toolchain"
   :variables {:module_name {:type "text"
                             :default "Greeter"
                             :required true
                             :description "Perl package name (letters/digits, no :: separators)"}
               :perl_version {:type "choice"
                              :default "5.40"
                              :choices ["5.36" "5.38" "5.40"]
                              :description "Minimum Perl version"}
               :license {:type "choice"
                         :default "perl_5"
                         :choices ["perl_5" "mit" "apache_2_0"]
                         :description "CPAN license identifier"}}})
