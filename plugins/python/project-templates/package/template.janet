(template/define
  {:id "python.package"
   :name "Python Package"
   :description "A src-layout Python library package with pyproject.toml and pytest. The importable package under src/ is the snake_case form of the project name."
   :category "library"
   :language "python"
   :source "."
   :toolchain "python.toolchain"
   :variables {:python_version {:type "choice"
                                :default "3.12"
                                :choices ["3.10" "3.11" "3.12" "3.13"]
                                :description "Minimum Python version"}}})
