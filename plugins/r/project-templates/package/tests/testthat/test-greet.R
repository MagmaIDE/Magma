test_that("greet() greets by name", {
  expect_equal(greet("world"), "Hello, world!")
})

test_that("greet() rejects non-character input", {
  expect_error(greet(42))
})
