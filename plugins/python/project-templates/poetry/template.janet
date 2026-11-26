(template/define
  {:id "python.poetry"
   :name "Python Package (Poetry)"
   :description "A Poetry-managed src-layout Python package with pytest wired to poetry run pytest. The importable package under src/ is the snake_case form of the project name."
   :category "library"
   :language "python"
   :source "."
   :toolchain "python.toolchain"
   :variables {:python_version {:type "choice"
                                :default "3.12"
                                :choices ["3.10" "3.11" "3.12" "3.13"]
                                :description "Python version constraint"}
               :author {:type "text"
                        :default "Your Name <you@example.com>"
                        :description "Author recorded in pyproject.toml"}}})
