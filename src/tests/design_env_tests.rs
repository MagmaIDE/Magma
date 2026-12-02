use kernel::state::design::{
    env_map, mask_env_text, parse_design_tokens, parse_env_file, scan_colors,
};

#[test]
fn scans_hex_and_rgba_colors_with_byte_offsets() {
    let css = "body { color: #f0a; background: #1e1e2e; border: rgba(255, 128, 0, 0.5); }";
    let swatches = scan_colors(css);
    assert_eq!(swatches.len(), 3);
    assert_eq!(swatches[0].raw, "#f0a");
    assert_eq!((swatches[0].r, swatches[0].g, swatches[0].b), (255, 0, 170));
    assert_eq!(swatches[1].raw, "#1e1e2e");
    assert_eq!((swatches[1].r, swatches[1].g, swatches[1].b), (30, 30, 46));
    assert_eq!(swatches[2].raw, "rgba(255, 128, 0, 0.5)");
    assert_eq!(
        (swatches[2].r, swatches[2].g, swatches[2].b, swatches[2].a),
        (255, 128, 0, 128)
    );
}

#[test]
fn parses_w3c_json_and_css_design_tokens() {
    let w3c = r##"{
      "color": {
        "$type": "color",
        "brand": { "primary": { "$value": "#3b82f6" } }
      },
      "spacing": { "sm": { "$type": "dimension", "$value": "8px" } }
    }"##;
    let tokens = parse_design_tokens(w3c);
    assert!(tokens.iter().any(|t| t.name == "color.brand.primary"
        && t.token_type == "color"
        && t.value == "#3b82f6"));
    assert!(
        tokens
            .iter()
            .any(|t| t.name == "spacing.sm" && t.token_type == "dimension" && t.value == "8px")
    );

    let css = ":root {\n  --surface-bg: #181825;\n  --radius-md: 6px;\n}\n";
    let css_tokens = parse_design_tokens(css);
    assert_eq!(css_tokens.len(), 2);
    assert_eq!(css_tokens[0].name, "--surface-bg");
    assert_eq!(css_tokens[0].token_type, "color");
}

#[test]
fn parses_and_masks_env_secrets() {
    let env_src = "# comment\nAPI_KEY=\"sk-secret-123\"\nexport PORT=8080\n";
    let entries = parse_env_file(env_src);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].key, "API_KEY");
    assert_eq!(entries[0].value, "sk-secret-123");
    assert_eq!(entries[1].key, "PORT");
    assert_eq!(entries[1].value, "8080");

    let masked = mask_env_text(env_src);
    assert!(masked.contains("API_KEY=••••••••"));
    assert!(!masked.contains("sk-secret-123"));

    let map = env_map(env_src);
    assert_eq!(
        map.get("API_KEY").map(String::as_str),
        Some("sk-secret-123")
    );
}
