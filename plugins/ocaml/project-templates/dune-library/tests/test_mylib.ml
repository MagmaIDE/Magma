let () =
  let got = Mylib.greet "world" in
  assert (got = "Hello, world!");
  print_endline "tests passed"
