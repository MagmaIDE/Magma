greet <- function(name) {
  stopifnot(is.character(name), length(name) == 1)
  paste0("Hello, ", name, "!")
}
