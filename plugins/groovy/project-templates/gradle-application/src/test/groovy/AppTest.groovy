import groovy.test.GroovyTestCase

class AppTest extends GroovyTestCase {

    void testGreetsByName() {
        assert App.greet('world') == 'Hello, world!'
    }
}
