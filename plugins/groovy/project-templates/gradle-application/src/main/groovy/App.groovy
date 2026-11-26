class App {

    static String greet(String name) {
        "Hello, $name!"
    }

    static void main(String[] args) {
        println greet('{{project_name}}')
    }
}
