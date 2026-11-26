class MainSpec extends munit.FunSuite {

  test("greets by name") {
    assertEquals(Main.greet("world"), "Hello, world!")
  }
}
