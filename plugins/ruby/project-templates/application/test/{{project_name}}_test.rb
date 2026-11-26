# frozen_string_literal: true

require "test_helper"

module {{project_name:pascal}}
  class ApplicationTest < Minitest::Test
    def test_greets_by_name
      assert_equal "Hello, world!", {{project_name:pascal}}.greet("world")
    end
  end
end
