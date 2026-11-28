//! Custom viewer panes and live preview sessions.
//!
//! Covers non-text file viewers (images, SVGs, CSV/TSV spreadsheets, Markdown,
//! diagrams like `.excalidraw`/`.mmd`) and live web dev-server previews.

use std::path::Path;

pub use crate::state::preview_md::{MarkdownBlock, MarkdownLink, parse_markdown_blocks};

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

