#include <iostream>
#include <string>

namespace {

std::string greet(const std::string &name) {
    return "Hello, " + name + "!";
}

}  // namespace

int main(int argc, char **argv) {
    std::string name = argc > 1 ? argv[1] : "{{project_name}}";
    std::cout << greet(name) << '\n';
    return 0;
}
