cmake_minimum_required(VERSION 3.16)

set(CMAKE_CXX_COMPILER {{compiler}})

project({{project_name}} LANGUAGES CXX)

set(CMAKE_CXX_STANDARD {{cpp_standard}})
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

add_executable({{project_name}} src/main.cpp)

add_custom_target(run
    COMMAND $<TARGET_FILE:{{project_name}}>
    DEPENDS {{project_name}})
