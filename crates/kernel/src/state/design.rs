//! Design-system helpers (inline color swatches, W3C/CSS design tokens) and
//! `.env` secret masking / profile loading.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorSwatch {
    pub start_byte: usize,
    pub end_byte: usize,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
    pub raw: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignToken {
    pub name: String,
    pub token_type: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvEntry {
    pub key: String,
    pub value: String,
    pub value_start: usize,
    pub value_end: usize,
}

/// Scan `text` for hex colors (`#RGB`, `#RRGGBB`, `#RRGGBBAA`) and `rgb(...)` /
/// `rgba(...)` literals, returning exact byte ranges and RGBA values.
pub fn scan_colors(text: &str) -> Vec<ColorSwatch> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'#' {
            let start = i;
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_hexdigit() {
                j += 1;
            }
            let hex_len = j - (i + 1);
            let boundary_ok = j == bytes.len() || !bytes[j].is_ascii_alphanumeric();
            if boundary_ok && let Some((r, g, b, a)) = parse_hex(&text[i + 1..j], hex_len) {
                out.push(ColorSwatch {
                    start_byte: start,
                    end_byte: j,
                    r,
                    g,
                    b,
                    a,
                    raw: text[start..j].to_string(),
                });
                i = j;
                continue;
            }
        } else if (text[i..].starts_with("rgb(") || text[i..].starts_with("rgba("))
            && let Some(rel_end) = text[i..].find(')')
        {
            let end = i + rel_end + 1;
            let open = text[i..end].find('(').unwrap();
            let inner = &text[i + open + 1..end - 1];
            if let Some((r, g, b, a)) = parse_rgb_args(inner) {
                out.push(ColorSwatch {
                    start_byte: i,
                    end_byte: end,
                    r,
                    g,
                    b,
                    a,
                    raw: text[i..end].to_string(),
                });
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn parse_hex(hex: &str, len: usize) -> Option<(u8, u8, u8, u8)> {
    match len {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some((r, g, b, 255))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b, 255))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some((r, g, b, a))
        }
        _ => None,
    }
}

fn parse_rgb_args(inner: &str) -> Option<(u8, u8, u8, u8)> {
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let r = parts[0].parse::<u8>().ok()?;
    let g = parts[1].parse::<u8>().ok()?;
    let b = parts[2].parse::<u8>().ok()?;
    let a = if parts.len() == 4 {
        let f = parts[3].parse::<f32>().ok()?.clamp(0.0, 1.0);
        (f * 255.0).round() as u8
    } else {
        255
    };
    Some((r, g, b, a))
}

/// Parse design tokens from either W3C Design Tokens JSON (`$value`/`$type`)
/// or CSS custom properties (`--token-name: value;`).
pub fn parse_design_tokens(text: &str) -> Vec<DesignToken> {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
        let mut out = Vec::new();
        walk_w3c_tokens(&val, String::new(), None, &mut out);
        if !out.is_empty() {
            return out;
        }
    }
    parse_css_tokens(text)
}

fn walk_w3c_tokens(
    val: &serde_json::Value,
    prefix: String,
    inherited_type: Option<&str>,
    out: &mut Vec<DesignToken>,
) {
    let Some(obj) = val.as_object() else {
        return;
    };
    let cur_type = obj
        .get("$type")
        .and_then(|v| v.as_str())
        .or(inherited_type);

    if let Some(raw_val) = obj.get("$value") {
        let value = match raw_val {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        if !prefix.is_empty() {
            out.push(DesignToken {
                name: prefix,
                token_type: cur_type.unwrap_or("unknown").to_string(),
                value,
            });
        }
        return;
    }
    for (k, v) in obj {
        if k.starts_with('$') {
            continue;
        }
        let next = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        walk_w3c_tokens(v, next, cur_type, out);
    }
}

fn parse_css_tokens(text: &str) -> Vec<DesignToken> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("--")
            && let Some((name, val_part)) = rest.split_once(':')
        {
            let value = val_part.trim().trim_end_matches(';').trim().to_string();
            let token_type = if value.starts_with('#') || value.starts_with("rgb") {
                "color"
            } else if value.ends_with("px") || value.ends_with("rem") || value.ends_with("em") {
                "dimension"
            } else {
                "custom"
            };
            out.push(DesignToken {
                name: format!("--{}", name.trim()),
                token_type: token_type.into(),
                value,
            });
        }
    }
    out
}

/// Parse `.env` key-value entries with exact byte spans for each value so
/// frontends can mask secrets without altering the underlying file.
pub fn parse_env_file(text: &str) -> Vec<EnvEntry> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let line_no_nl = line.trim_end_matches(['\r', '\n']);
        let trimmed_start = line_no_nl.len() - line_no_nl.trim_start().len();
        let trimmed = &line_no_nl[trimmed_start..];
        if !trimmed.is_empty() && !trimmed.starts_with('#') {
            let stripped = trimmed.strip_prefix("export ").unwrap_or(trimmed);
            let export_len = trimmed.len() - stripped.len();
            if let Some(eq_rel) = stripped.find('=') {
                let key = stripped[..eq_rel].trim();
                let raw_val = &stripped[eq_rel + 1..];
                let val_start = offset + trimmed_start + export_len + eq_rel + 1;
                let val_end = val_start + raw_val.len();
                let unquoted = raw_val
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();
                if !key.is_empty() {
                    out.push(EnvEntry {
                        key: key.to_string(),
                        value: unquoted,
                        value_start: val_start,
                        value_end: val_end,
                    });
                }
            }
        }
        offset += line.len();
    }
    out
}

/// Return a display-safe copy of `.env` text with every non-empty value masked.
pub fn mask_env_text(text: &str) -> String {
    let entries = parse_env_file(text);
    if entries.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for entry in entries {
        if entry.value_start >= cursor && entry.value_end <= text.len() {
            out.push_str(&text[cursor..entry.value_start]);
            if entry.value_end > entry.value_start {
                out.push_str("••••••••");
            }
            cursor = entry.value_end;
        }
    }
    out.push_str(&text[cursor..]);
    out
}

/// Parse a `.env` file into a plain `HashMap` for injecting into `RunConfig::env`.
pub fn env_map(text: &str) -> HashMap<String, String> {
    parse_env_file(text)
        .into_iter()
        .map(|e| (e.key, e.value))
        .collect()
}
