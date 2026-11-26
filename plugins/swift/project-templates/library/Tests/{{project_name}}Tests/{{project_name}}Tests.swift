import XCTest
@testable import {{project_name}}

final class {{project_name}}Tests: XCTestCase {
    func testGreetsByName() {
        XCTAssertEqual({{project_name}}.greet("world"), "Hello, world!")
    }
}
