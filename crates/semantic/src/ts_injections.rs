//! Tree-sitter language injections — embedded languages inside a host buffer.
//!
//! Supports both tree-sitter `injections.scm` queries (`@injection.content` /
//! `@injection.language`) and structural fallbacks for Markdown fenced code
//! blocks and HTML/Vue/Svelte/Astro `<script>` / `<style>` regions.

use std::collections::HashMap;

use crate::ts_registry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectionRange {
    pub start_byte: usize,
    pub end_byte: usize,
    pub language: String,
}

#[derive(Debug, Default)]
pub struct InjectionRegistry {
    queries: HashMap<String, String>,
}

impl InjectionRegistry {
    pub fn register(&mut self, host_language: &str, query: String) {
        self.queries.insert(host_language.to_string(), query);
    }

    pub fn query_for(&self, host_language: &str) -> Option<&str> {
        self.queries.get(host_language).map(String::as_str)
    }

    pub fn extract(&self, host_language: &str, text: &str) -> Vec<InjectionRange> {
        extract_injections(host_language, text, self.query_for(host_language))
    }
}

/// Extract embedded language ranges in `text` for `host_language`.
pub fn extract_injections(
    host_language: &str,
    text: &str,
    custom_query: Option<&str>,
) -> Vec<InjectionRange> {
    if let Some(q) = custom_query
        && let Some(captures) = ts_registry::run_query(host_language, text, q)
    {
        let ranges = pair_query_captures(&captures, text);
        if !ranges.is_empty() {
            return ranges;
        }
    }
    match host_language {
        "markdown" | "mdx" => extract_markdown_fences(text),
        "html" | "vue" | "svelte" | "astro" => extract_html_blocks(text),
        _ => Vec::new(),
    }
}

/// Highlight `text` with `host_query` and merge highlights from any injected
/// embedded languages whose grammars and queries are available.
pub fn highlight_with_injections(
    host_language: &str,
    text: &str,
    host_query: &str,
    injection_query: Option<&str>,
    child_queries: &HashMap<String, String>,
) -> Vec<(usize, usize, String)> {
    let mut out = ts_registry::run_query(host_language, text, host_query).unwrap_or_default();
    for range in extract_injections(host_language, text, injection_query) {
        let Some(child_q) = child_queries.get(&range.language) else {
            continue;
        };
        if range.end_byte > text.len() || range.start_byte >= range.end_byte {
            continue;
        }
        let slice = &text[range.start_byte..range.end_byte];
        if let Some(child_caps) = ts_registry::run_query(&range.language, slice, child_q) {
            for (s, e, scope) in child_caps {
                out.push((range.start_byte + s, range.start_byte + e, scope));
            }
        }
    }
    out.sort_by_key(|(s, e, _)| (*s, *e));
    out
}

fn pair_query_captures(
    captures: &[(usize, usize, String)],
    text: &str,
) -> Vec<InjectionRange> {
    let mut out = Vec::new();
    let mut pending_lang: Option<String> = None;
    for (start, end, name) in captures {
        if *end > text.len() || *start >= *end {
            continue;
        }
        if name == "injection.language" {
            pending_lang = Some(normalize_lang(text[*start..*end].trim()));
        } else if name == "injection.content" {
            if let Some(lang) = pending_lang.take() {
                out.push(InjectionRange {
                    start_byte: *start,
                    end_byte: *end,
                    language: lang,
                });
            }
        }
    }
    out
}

fn extract_markdown_fences(text: &str) -> Vec<InjectionRange> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    let mut active: Option<(String, usize, usize)> = None; // (lang, content_start, fence_len)

    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let bytes_len = line.len();
        if let Some((lang, content_start, fence_len)) = &active {
            let backticks = trimmed.bytes().take_while(|&b| b == b'`').count();
            if backticks >= *fence_len && trimmed[backticks..].trim().is_empty() {
                if offset > *content_start {
                    out.push(InjectionRange {
                        start_byte: *content_start,
                        end_byte: offset,
                        language: lang.clone(),
                    });
                }
                active = None;
            }
        } else {
            let backticks = trimmed.bytes().take_while(|&b| b == b'`').count();
            if backticks >= 3 {
                let info = trimmed[backticks..].split_whitespace().next().unwrap_or("");
                if !info.is_empty() {
                    active = Some((normalize_lang(info), offset + bytes_len, backticks));
                }
            }
        }
        offset += bytes_len;
    }
    out
}

fn extract_html_blocks(text: &str) -> Vec<InjectionRange> {
    let mut out = Vec::new();
    let lower = text.to_ascii_lowercase();
    for (tag, default_lang) in [("script", "javascript"), ("style", "css")] {
        let open_needle = format!("<{tag}");
        let close_needle = format!("</{tag}>");
        let mut cursor = 0usize;
        while let Some(rel_open) = lower[cursor..].find(&open_needle) {
            let open_pos = cursor + rel_open;
            let Some(rel_gt) = lower[open_pos..].find('>') else {
                break;
            };
            let header = &lower[open_pos..open_pos + rel_gt];
            let content_start = open_pos + rel_gt + 1;
            let Some(rel_close) = lower[content_start..].find(&close_needle) else {
                break;
            };
            let content_end = content_start + rel_close;
            let lang = detect_tag_lang(header, default_lang);
            if content_end > content_start {
                out.push(InjectionRange {
                    start_byte: content_start,
                    end_byte: content_end,
                    language: lang,
                });
            }
            cursor = content_end + close_needle.len();
        }
    }
    out.sort_by_key(|r| r.start_byte);
    out
}

fn detect_tag_lang(header_lower: &str, default_lang: &str) -> String {
    if header_lower.contains("lang=\"ts\"")
        || header_lower.contains("lang='ts'")
        || header_lower.contains("lang=\"typescript\"")
    {
        "typescript".into()
    } else if header_lower.contains("lang=\"scss\"") || header_lower.contains("lang='scss'") {
        "scss".into()
    } else {
        default_lang.into()
    }
}

fn normalize_lang(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "rs" => "rust".into(),
        "ts" | "tsx" => "typescript".into(),
        "js" | "jsx" => "javascript".into(),
        "py" => "python".into(),
        "sh" | "bash" | "zsh" => "sh".into(),
        "yml" => "yaml".into(),
        other => other.to_string(),
    }
}
