export function greet(name: string): string {
  return `Hello, ${name}!`;
}

console.log(greet("{{project_name}}"));
