//! Pure parsing and formatting helpers for preview panes (URL detection,
//! CSV/TSV parsing, and Markdown-to-HTML rendering).

use crate::state::preview::CsvPreview;

/// Detect a local dev-server URL (`http://localhost:...`, `http://127.0.0.1:...`,
/// `http://[::1]:...`) in a line of task or terminal output.
pub fn detect_dev_server_url(line: &str) -> Option<String> {
    for prefix in [
        "http://localhost:",
        "https://localhost:",
        "http://127.0.0.1:",
        "https://127.0.0.1:",
        "http://[::1]:",
        "http://0.0.0.0:",
    ] {
        if let Some(start) = line.find(prefix) {
            let rest = &line[start..];
            let end = rest
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '>' | ',')
                })
                .unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches('/');
            if url.len() > prefix.len() {
                return Some(url.to_string());
            }
        }
    }
    None
}

/// Parse CSV or TSV text into headers and rows, honoring RFC-4180 quotes.
pub fn parse_csv_preview(text: &str, max_rows: usize) -> CsvPreview {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(first) = lines.next() else {
        return CsvPreview {
            headers: Vec::new(),
            rows: Vec::new(),
        };
    };
    let delim = if first.contains('\t') && !first.contains(',') {
        '\t'
    } else {
        ','
    };
    let headers = split_delimited_row(first, delim);
    let mut rows = Vec::new();
    for line in lines.take(max_rows) {
        rows.push(split_delimited_row(line, delim));
    }
    CsvPreview { headers, rows }
}

fn split_delimited_row(line: &str, delim: char) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == delim {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

/// Convert Markdown (including fenced Mermaid / code blocks) into clean HTML
/// suitable for a live preview pane.
pub fn render_markdown_preview(md: &str) -> String {
    let mut html = String::with_capacity(md.len() + 128);
    let mut in_code: Option<String> = None;
    let mut in_list = false;

    for line in md.lines() {
        if let Some(lang) = &in_code {
            if line.trim_start().starts_with("```") {
                if lang == "mermaid" {
                    html.push_str("</div>\n");
                } else {
                    html.push_str("</code></pre>\n");
                }
                in_code = None;
            } else {
                html.push_str(&escape_html(line));
                html.push('\n');
            }
            continue;
        }
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_list {
                html.push_str("</ul>\n");
                in_list = false;
            }
            let lang = rest.trim().to_ascii_lowercase();
            if lang == "mermaid" {
                html.push_str("<div class=\"mermaid\">\n");
            } else {
                html.push_str(&format!(
                    "<pre><code class=\"lang-{}\">",
                    escape_html(&lang)
                ));
            }
            in_code = Some(lang);
            continue;
        }
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            if !in_list {
                html.push_str("<ul>\n");
                in_list = true;
            }
            html.push_str(&format!("<li>{}</li>\n", escape_html(item)));
            continue;
        }
        if in_list {
            html.push_str("</ul>\n");
            in_list = false;
        }
        let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
            let body = escape_html(trimmed[hashes + 1..].trim());
            html.push_str(&format!("<h{hashes}>{body}</h{hashes}>\n"));
        } else if !trimmed.is_empty() {
            html.push_str(&format!("<p>{}</p>\n", escape_html(trimmed)));
        }
    }
    if in_list {
        html.push_str("</ul>\n");
    }
    html
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
