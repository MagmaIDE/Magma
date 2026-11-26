Gem::Specification.new do |spec|
  spec.name = "{{project_name}}"
  spec.version = "0.1.0"
  spec.summary = "A short summary of {{project_name}}."
  spec.description = "A longer description of {{project_name}}."
  spec.authors = ["{{author}}"]
  spec.license = "MIT"

  spec.required_ruby_version = ">= {{ruby_version}}.0"

  spec.files = Dir["lib/**/*.rb"] + ["bin/app"]
  spec.bindir = "bin"
  spec.executables = ["app"]
  spec.require_paths = ["lib"]
end
