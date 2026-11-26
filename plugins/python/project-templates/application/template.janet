(template/define
  {:id "python.application"
   :name "Python Application"
   :description "A Python script application with pyproject.toml and pytest tests."
   :category "application"
   :language "python"
   :source "."
   :toolchain "python.toolchain"
   :variables {:python_version {:type "choice"
                                :default "3.12"
                                :choices ["3.10" "3.11" "3.12" "3.13"]
                                :description "Minimum Python version"}}})
