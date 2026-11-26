import XCTest
@testable import {{project_name:snake}}

final class {{project_name:pascal}}Tests: XCTestCase {
    func testGreetsByName() {
        XCTAssertEqual({{project_name:pascal}}.greet("world"), "Hello, world!")
    }
}
