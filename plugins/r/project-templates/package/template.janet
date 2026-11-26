(template/define
  {:id "r.package"
   :name "R Package"
   :description "An R package with DESCRIPTION, NAMESPACE, testthat tests, and Rscript-based test actions."
   :category "library"
   :language "r"
   :source "."
   :toolchain "r.toolchain"
   :variables {:r_version {:type "choice"
                           :default "4.5"
                           :choices ["4.3" "4.4" "4.5"]
                           :description "Minimum R version"}
               :license {:type "choice"
                         :default "GPL-3"
                         :choices ["MIT" "GPL-3" "Apache-2.0"]
                         :description "License recorded in DESCRIPTION"}}})
