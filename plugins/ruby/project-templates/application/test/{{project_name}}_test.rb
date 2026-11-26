# frozen_string_literal: true

require "test_helper"

module {{module_name}}
  class ApplicationTest < Minitest::Test
    def test_greets_by_name
      assert_equal "Hello, world!", {{module_name}}.greet("world")
    end
  end
end
