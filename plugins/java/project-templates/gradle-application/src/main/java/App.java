public final class App {

    public static String greet(String name) {
        return "Hello, %s!".formatted(name);
    }

    public static void main(String[] args) {
        System.out.println(greet("{{project_name}}"));
    }
}
