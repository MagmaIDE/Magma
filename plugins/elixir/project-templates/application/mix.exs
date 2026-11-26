defmodule {{project_name:pascal}}.MixProject do
  use Mix.Project

  def project do
    [
      app: :"{{project_name}}",
      version: "0.1.0",
      elixir: "~> {{elixir_version}}",
      start_permanent: Mix.env() == :prod,
      deps: deps()
    ]
  end

  def application do
    [
      extra_applications: [:logger],
      mod: { {{project_name:pascal}}.Application, []}
    ]
  end

  defp deps do
    []
  end
end
