//! Custom viewer panes and live preview sessions.
//!
//! Covers non-text file viewers (images, SVGs, CSV/TSV spreadsheets, Markdown,
//! diagrams like `.excalidraw`/`.mmd`) and live web dev-server previews.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerKind {
    Image,
    Svg,
    Markdown,
    Csv,
    WebPreview,
    Diagram,
    Design,
}

impl ViewerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewerKind::Image => "image",
            ViewerKind::Svg => "svg",
            ViewerKind::Markdown => "markdown",
            ViewerKind::Csv => "csv",
            ViewerKind::WebPreview => "web",
            ViewerKind::Diagram => "diagram",
            ViewerKind::Design => "design",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "image" => Some(ViewerKind::Image),
            "svg" => Some(ViewerKind::Svg),
            "markdown" | "md" => Some(ViewerKind::Markdown),
            "csv" | "tsv" | "table" => Some(ViewerKind::Csv),
            "web" | "web-preview" | "webview" => Some(ViewerKind::WebPreview),
            "diagram" | "excalidraw" | "mermaid" => Some(ViewerKind::Diagram),
            "design" | "figma" | "tokens" => Some(ViewerKind::Design),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomViewerSpec {
    pub id: String,
    pub kind: ViewerKind,
    pub extensions: Vec<String>,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewSession {
    pub id: u64,
    pub kind: ViewerKind,
    pub title: String,
    pub source_path: Option<String>,
    pub url: Option<String>,
    pub content: String,
    pub viewport: String,
    pub zoom: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvPreview {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownBlock {
    /// `"heading"`, `"paragraph"`, `"code"`, `"mermaid"`, `"bullet"`, `"quote"`, `"rule"`,
    /// `"table-header"`, `"table-row"`.
    pub kind: String,
    pub level: u8,
    pub lang: String,
    pub text: String,
    pub cells: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMode {
    #[default]
    Editor,
    Split,
    Preview,
}

impl PreviewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            PreviewMode::Editor => "editor",
            PreviewMode::Split => "split",
            PreviewMode::Preview => "preview",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "editor" => Some(PreviewMode::Editor),
            "split" => Some(PreviewMode::Split),
            "preview" | "only" => Some(PreviewMode::Preview),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct PreviewRegistry {
    viewers: Vec<CustomViewerSpec>,
    sessions: Vec<PreviewSession>,
    next_id: u64,
    pub active_session: Option<u64>,
    pub mode: PreviewMode,
    pub last_dev_server_url: Option<String>,
}

impl Default for PreviewRegistry {
    fn default() -> Self {
        let mut reg = PreviewRegistry {
            viewers: Vec::new(),
            sessions: Vec::new(),
            next_id: 1,
            active_session: None,
            mode: PreviewMode::Editor,
            last_dev_server_url: None,
        };
        let defaults = [
            ("builtin.image", ViewerKind::Image, &["png", "jpg", "jpeg", "webp", "gif", "bmp"][..], "Image Viewer"),
            ("builtin.svg", ViewerKind::Svg, &["svg"][..], "SVG Preview"),
            ("builtin.markdown", ViewerKind::Markdown, &["md", "mdx", "markdown"][..], "Markdown Preview"),
            ("builtin.csv", ViewerKind::Csv, &["csv", "tsv"][..], "Table Viewer"),
            ("builtin.diagram", ViewerKind::Diagram, &["excalidraw", "drawio", "mmd", "mermaid"][..], "Diagram Canvas"),
            ("builtin.design", ViewerKind::Design, &["tokens.json", "fig"][..], "Design Inspector"),
        ];
        for (id, kind, exts, title) in defaults {
            reg.viewers.push(CustomViewerSpec {
                id: id.into(),
                kind,
                extensions: exts.iter().map(|s| (*s).into()).collect(),
                title: title.into(),
            });
        }
        reg
    }
}

impl PreviewRegistry {
    pub fn register(&mut self, spec: CustomViewerSpec) -> Result<(), String> {
        if spec.id.is_empty() {
            return Err("viewer :id is required".into());
        }
        if spec.extensions.is_empty() {
            return Err(format!("viewer {}: at least one extension is required", spec.id));
        }
        match self.viewers.iter_mut().find(|v| v.id == spec.id) {
            Some(slot) => *slot = spec,
            None => self.viewers.push(spec),
        }
        Ok(())
    }

    pub fn viewer_for_path(&self, path: &str) -> Option<&CustomViewerSpec> {
        let lower = path.to_ascii_lowercase();
        let ext = Path::new(&lower)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        // Plugin-registered viewers win over builtins by scanning in reverse.
        self.viewers.iter().rev().find(|v| {
            v.extensions.iter().any(|candidate| {
                if candidate.contains('.') {
                    lower.ends_with(&format!(".{candidate}")) || lower.ends_with(candidate)
                } else {
                    ext == candidate
                }
            })
        })
    }

    pub fn open_session(
        &mut self,
        kind: ViewerKind,
        title: String,
        source_path: Option<String>,
        url: Option<String>,
        content: String,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.sessions.push(PreviewSession {
            id,
            kind,
            title,
            source_path,
            url,
            content,
            viewport: "desktop".into(),
            zoom: 1.0,
        });
        self.active_session = Some(id);
        if self.mode == PreviewMode::Editor {
            self.mode = PreviewMode::Split;
        }
        id
    }

    pub fn get(&self, id: u64) -> Option<&PreviewSession> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut PreviewSession> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn close_session(&mut self, id: u64) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|s| s.id != id);
        if self.active_session == Some(id) {
            self.active_session = self.sessions.last().map(|s| s.id);
        }
        if self.active_session.is_none() {
            self.mode = PreviewMode::Editor;
        }
        self.sessions.len() < before
    }

    pub fn set_viewport(&mut self, id: u64, preset: &str) -> bool {
        if !matches!(preset, "desktop" | "tablet" | "mobile") {
            return false;
        }
        if let Some(s) = self.get_mut(id) {
            s.viewport = preset.to_string();
            true
        } else {
            false
        }
    }

    pub fn sessions(&self) -> &[PreviewSession] {
        &self.sessions
    }
}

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
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '>' | ','))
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
                html.push_str(&format!("<pre><code class=\"lang-{}\">", escape_html(&lang)));
            }
            in_code = Some(lang);
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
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

/// Parse Markdown into structured blocks for native Slint rendering (headings,
/// paragraphs, fenced code / Mermaid blocks, lists, blockquotes, tables, rules).
pub fn parse_markdown_blocks(md: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let mut in_code: Option<String> = None;
    let mut code_buf = String::new();
    let mut para_buf = String::new();
    let lines: Vec<&str> = md.lines().collect();

    let flush_para = |para: &mut String, out: &mut Vec<MarkdownBlock>| {
        if !para.trim().is_empty() {
            out.push(MarkdownBlock {
                kind: "paragraph".into(),
                level: 0,
                lang: String::new(),
                text: clean_inline_markdown(para.trim()),
                cells: Vec::new(),
            });
            para.clear();
        }
    };

    let mut idx = 0usize;
    while idx < lines.len() {
        let line = lines[idx];
        idx += 1;
        let trimmed = line.trim_start();
        if let Some(lang) = &in_code {
            if trimmed.starts_with("```") {
                let kind = if lang == "mermaid" { "mermaid" } else { "code" };
                blocks.push(MarkdownBlock {
                    kind: kind.into(),
                    level: 0,
                    lang: lang.clone(),
                    text: code_buf.trim_end().to_string(),
                    cells: Vec::new(),
                });
                code_buf.clear();
                in_code = None;
            } else {
                if !code_buf.is_empty() {
                    code_buf.push('\n');
                }
                code_buf.push_str(line);
            }
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("```") {
            flush_para(&mut para_buf, &mut blocks);
            in_code = Some(rest.trim().to_ascii_lowercase());
            continue;
        }

        let t = trimmed.trim_end();
        if t.is_empty() {
            flush_para(&mut para_buf, &mut blocks);
            continue;
        }

        // Pipe table: header row followed by a `|---|` separator row
        if t.contains('|')
            && idx < lines.len()
            && is_table_separator(lines[idx].trim())
        {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MarkdownBlock {
                kind: "table-header".into(),
                level: 0,
                lang: String::new(),
                text: String::new(),
                cells: split_md_table_row(t),
            });
            idx += 1; // skip separator row
            while idx < lines.len() {
                let row_line = lines[idx].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                blocks.push(MarkdownBlock {
                    kind: "table-row".into(),
                    level: 0,
                    lang: String::new(),
                    text: String::new(),
                    cells: split_md_table_row(row_line),
                });
                idx += 1;
            }
            continue;
        }

        if matches!(t, "---" | "***" | "___")
            || (t.len() >= 3 && (t.bytes().all(|b| b == b'-') || t.bytes().all(|b| b == b'*')))
        {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MarkdownBlock {
                kind: "rule".into(),
                level: 0,
                lang: String::new(),
                text: String::new(),
                cells: Vec::new(),
            });
            continue;
        }

        let hashes = t.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) && t.as_bytes().get(hashes) == Some(&b' ') {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MarkdownBlock {
                kind: "heading".into(),
                level: hashes as u8,
                lang: String::new(),
                text: clean_inline_markdown(t[hashes + 1..].trim()),
                cells: Vec::new(),
            });
            continue;
        }

        if let Some(quote) = t.strip_prefix("> ").or_else(|| (t == ">").then_some("")) {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MarkdownBlock {
                kind: "quote".into(),
                level: 0,
                lang: String::new(),
                text: clean_inline_markdown(quote.trim()),
                cells: Vec::new(),
            });
            continue;
        }

        if let Some(item) = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("+ "))
        {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MarkdownBlock {
                kind: "bullet".into(),
                level: 0,
                lang: String::new(),
                text: clean_inline_markdown(item.trim()),
                cells: Vec::new(),
            });
            continue;
        }

        if !para_buf.is_empty() {
            para_buf.push(' ');
        }
        para_buf.push_str(t);
    }

    if let Some(lang) = in_code {
        let kind = if lang == "mermaid" { "mermaid" } else { "code" };
        blocks.push(MarkdownBlock {
            kind: kind.into(),
            level: 0,
            lang,
            text: code_buf.trim_end().to_string(),
            cells: Vec::new(),
        });
    }
    flush_para(&mut para_buf, &mut blocks);
    blocks
}

fn is_table_separator(line: &str) -> bool {
    if !line.contains('-') || !line.contains('|') {
        return false;
    }
    line.chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_md_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim().trim_start_matches('|').trim_end_matches('|');
    trimmed
        .split('|')
        .map(|cell| clean_inline_markdown(cell.trim()))
        .collect()
}

fn clean_inline_markdown(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // Inline links: [label](url) -> label
        if chars[i] == '['
            && let Some(close_br) = chars[i + 1..].iter().position(|&c| c == ']')
        {
            let br_idx = i + 1 + close_br;
            if br_idx + 1 < chars.len()
                && chars[br_idx + 1] == '('
                && let Some(close_p) = chars[br_idx + 2..].iter().position(|&c| c == ')')
            {
                for &c in &chars[i + 1..br_idx] {
                    out.push(c);
                }
                i = br_idx + 2 + close_p + 1;
                continue;
            }
        }
        // Strip ** / __ / ~~ / ` markers while preserving inner text
        if i + 1 < chars.len()
            && ((chars[i] == '*' && chars[i + 1] == '*')
                || (chars[i] == '_' && chars[i + 1] == '_')
                || (chars[i] == '~' && chars[i + 1] == '~'))
        {
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
