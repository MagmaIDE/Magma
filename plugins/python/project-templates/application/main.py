def greet(name: str) -> str:
    return f"Hello, {name}!"


def main() -> None:
    print(greet("{{project_name}}"))


if __name__ == "__main__":
    main()
