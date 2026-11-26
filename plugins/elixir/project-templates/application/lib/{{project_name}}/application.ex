defmodule {{project_name:pascal}}.Application do
  use Application

  @impl true
  def start(_type, _args) do
    children = []

    Supervisor.start_link(children, strategy: :one_for_one, name: {{project_name:pascal}}.Supervisor)
  end
end
