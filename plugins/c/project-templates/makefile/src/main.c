#include <stdio.h>

static const char *greet(const char *name) {
    static char buf[128];
    snprintf(buf, sizeof buf, "Hello, %s!", name);
    return buf;
}

int main(int argc, char **argv) {
    printf("%s\n", greet(argc > 1 ? argv[1] : "{{project_name}}"));
    return 0;
}
