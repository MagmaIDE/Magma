use kernel::semantic::LspRegistry;
use kernel::semantic::ts_injections::{InjectionRegistry, extract_injections};

#[test]
fn multilsp_registry_attaches_deduplicates_and_detaches_servers() {
    let mut reg = LspRegistry::default();
    reg.attach_buffer_language(42, "typescript");
    reg.attach_buffer_language(42, "tailwindcss");
    reg.attach_buffer_language(42, "eslint");
    reg.attach_buffer_language(42, "tailwindcss");

    assert_eq!(
        reg.languages_for_buffer(42),
        vec!["typescript", "tailwindcss", "eslint"]
    );
    assert_eq!(reg.language_for_buffer(42).as_deref(), Some("typescript"));

    reg.detach_buffer_language(42, "tailwindcss");
    assert_eq!(reg.languages_for_buffer(42), vec!["typescript", "eslint"]);

    reg.forget_buffer(42);
    assert!(reg.languages_for_buffer(42).is_empty());
}

#[test]
fn extracts_markdown_fenced_code_injections() {
    let md = "# Title\n\n```rs\nfn main() {}\n```\n\n```ts\nconst x = 1;\n```\n";
    let ranges = extract_injections("markdown", md, None);
    assert_eq!(ranges.len(), 2);
    assert_eq!(ranges[0].language, "rust");
    assert_eq!(
        &md[ranges[0].start_byte..ranges[0].end_byte],
        "fn main() {}\n"
    );
    assert_eq!(ranges[1].language, "typescript");
    assert_eq!(
        &md[ranges[1].start_byte..ranges[1].end_byte],
        "const x = 1;\n"
    );
}

#[test]
fn extracts_vue_script_and_style_injections() {
    let vue = "<template><div/></template>\n<script lang=\"ts\">const a = 1;</script>\n<style lang=\"scss\">.a { color: red; }</style>\n";
    let reg = InjectionRegistry::default();
    let ranges = reg.extract("vue", vue);
    assert_eq!(ranges.len(), 2);
    assert_eq!(ranges[0].language, "typescript");
    assert_eq!(
        &vue[ranges[0].start_byte..ranges[0].end_byte],
        "const a = 1;"
    );
    assert_eq!(ranges[1].language, "scss");
    assert_eq!(
        &vue[ranges[1].start_byte..ranges[1].end_byte],
        ".a { color: red; }"
    );
}
