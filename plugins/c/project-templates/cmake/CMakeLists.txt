cmake_minimum_required(VERSION 3.16)

set(CMAKE_C_COMPILER {{compiler}})

project({{project_name}} LANGUAGES C)

set(CMAKE_C_STANDARD {{c_standard}})
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

add_executable({{project_name}} src/main.c)

add_custom_target(run
    COMMAND $<TARGET_FILE:{{project_name}}>
    DEPENDS {{project_name}})
