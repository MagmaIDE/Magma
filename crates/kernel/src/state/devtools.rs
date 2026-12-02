//! Everyday dev tooling: `.http`/`.rest` request parsing, Test Explorer state
//! & discovery, and LCOV line-coverage parsing.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequestSpec {
    pub name: Option<String>,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub start_line: usize,
    pub end_line: usize,
}

const HTTP_METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// Parse `.http` / `.rest` files into executable request blocks.
/// Supports `###` separators, `@var = value` file-level variables (`{{var}}`),
/// headers, and request bodies.
pub fn parse_http_requests(text: &str) -> Vec<HttpRequestSpec> {
    let mut vars: HashMap<String, String> = HashMap::new();
    let lines: Vec<&str> = text.lines().collect();
    for line in &lines {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('@')
            && let Some((k, v)) = rest.split_once('=')
        {
            vars.insert(k.trim().to_string(), v.trim().to_string());
        }
    }

    let mut blocks: Vec<(Option<String>, usize, usize)> = Vec::new();
    let mut block_start = 0usize;
    let mut block_name: Option<String> = None;

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("###") {
            if idx > block_start {
                blocks.push((block_name.take(), block_start, idx - 1));
            }
            let title = rest.trim();
            block_name = if title.is_empty() {
                None
            } else {
                Some(title.to_string())
            };
            block_start = idx + 1;
        }
    }
    if block_start < lines.len() {
        blocks.push((block_name, block_start, lines.len() - 1));
    }

    let mut out = Vec::new();
    for (name, start, end) in blocks {
        if let Some(req) = parse_single_block(&lines[start..=end], start, end, name, &vars) {
            out.push(req);
        }
    }
    out
}

pub fn request_at_line(text: &str, line: usize) -> Option<HttpRequestSpec> {
    parse_http_requests(text)
        .into_iter()
        .find(|r| line >= r.start_line && line <= r.end_line)
}

fn parse_single_block(
    slice: &[&str],
    start_line: usize,
    end_line: usize,
    name: Option<String>,
    vars: &HashMap<String, String>,
) -> Option<HttpRequestSpec> {
    let mut method = String::new();
    let mut url = String::new();
    let mut headers = Vec::new();
    let mut body_lines = Vec::new();
    let mut in_body = false;
    let mut req_line_idx = start_line;

    for (i, raw) in slice.iter().enumerate() {
        let trimmed = raw.trim();
        if method.is_empty() {
            if trimmed.is_empty()
                || trimmed.starts_with('#')
                || trimmed.starts_with("//")
                || trimmed.starts_with('@')
            {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let first = parts.next()?;
            let second = parts.next()?;
            if !HTTP_METHODS.contains(&first) {
                return None;
            }
            method = first.to_string();
            url = interpolate_vars(second, vars);
            req_line_idx = start_line + i;
            continue;
        }
        if !in_body {
            if trimmed.is_empty() {
                in_body = true;
                continue;
            }
            if let Some((k, v)) = raw.split_once(':') {
                headers.push((k.trim().to_string(), interpolate_vars(v.trim(), vars)));
            }
        } else {
            body_lines.push(interpolate_vars(raw, vars));
        }
    }
    if method.is_empty() {
        return None;
    }
    Some(HttpRequestSpec {
        name,
        method,
        url,
        headers,
        body: body_lines.join("\n").trim().to_string(),
        start_line: req_line_idx,
        end_line,
    })
}

fn interpolate_vars(input: &str, vars: &HashMap<String, String>) -> String {
    let mut out = input.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{{{k}}}}}"), v);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestStatus {
    Unknown,
    Running,
    Passed,
    Failed,
    Skipped,
}

impl TestStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TestStatus::Unknown => "unknown",
            TestStatus::Running => "running",
            TestStatus::Passed => "passed",
            TestStatus::Failed => "failed",
            TestStatus::Skipped => "skipped",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "unknown" => Some(TestStatus::Unknown),
            "running" => Some(TestStatus::Running),
            "passed" | "pass" | "ok" => Some(TestStatus::Passed),
            "failed" | "fail" => Some(TestStatus::Failed),
            "skipped" | "skip" | "ignored" => Some(TestStatus::Skipped),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestItem {
    pub id: String,
    pub name: String,
    pub file: String,
    pub line: usize,
    pub runner: String,
    pub status: TestStatus,
}

#[derive(Debug, Default)]
pub struct TestExplorerState {
    items: Vec<TestItem>,
}

impl TestExplorerState {
    pub fn upsert_for_file(&mut self, file: &str, mut discovered: Vec<TestItem>) {
        self.items.retain(|i| i.file != file);
        self.items.append(&mut discovered);
    }

    pub fn set_status(&mut self, id: &str, status: TestStatus) -> bool {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.status = status;
            true
        } else {
            false
        }
    }

    pub fn items(&self) -> &[TestItem] {
        &self.items
    }

    pub fn summary(&self) -> (usize, usize, usize) {
        let passed = self
            .items
            .iter()
            .filter(|i| i.status == TestStatus::Passed)
            .count();
        let failed = self
            .items
            .iter()
            .filter(|i| i.status == TestStatus::Failed)
            .count();
        (passed, failed, self.items.len())
    }
}

/// Discover test functions in source text for Rust, JS/TS, Python, and Go.
pub fn discover_tests_in_text(file: &str, language: &str, text: &str) -> Vec<TestItem> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    match language {
        "rust" => {
            let mut saw_attr = false;
            for (idx, line) in lines.iter().enumerate() {
                let t = line.trim();
                if t == "#[test]" || t.ends_with("::test]") {
                    saw_attr = true;
                    continue;
                }
                if saw_attr
                    && let Some(rest) = t
                        .strip_prefix("fn ")
                        .or_else(|| t.strip_prefix("async fn "))
                {
                    let name = rest.split('(').next().unwrap_or("").trim();
                    if !name.is_empty() {
                        out.push(TestItem {
                            id: format!("{file}::{name}"),
                            name: name.to_string(),
                            file: file.to_string(),
                            line: idx,
                            runner: "cargo".into(),
                            status: TestStatus::Unknown,
                        });
                    }
                    saw_attr = false;
                } else if !t.is_empty() && !t.starts_with("#[") && !t.starts_with("//") {
                    saw_attr = false;
                }
            }
        }
        "typescript" | "javascript" => {
            for (idx, line) in lines.iter().enumerate() {
                let t = line.trim();
                for prefix in ["test(", "it("] {
                    if let Some(rest) = t.strip_prefix(prefix) {
                        let quote = rest.chars().next();
                        if matches!(quote, Some('"') | Some('\'') | Some('`')) {
                            let q = quote.unwrap();
                            if let Some(end) = rest[1..].find(q) {
                                let name = &rest[1..1 + end];
                                out.push(TestItem {
                                    id: format!("{file}::{name}"),
                                    name: name.to_string(),
                                    file: file.to_string(),
                                    line: idx,
                                    runner: "vitest".into(),
                                    status: TestStatus::Unknown,
                                });
                            }
                        }
                    }
                }
            }
        }
        "python" => {
            for (idx, line) in lines.iter().enumerate() {
                let t = line.trim();
                if let Some(rest) = t
                    .strip_prefix("def test_")
                    .or_else(|| t.strip_prefix("async def test_"))
                {
                    let tail = rest.split('(').next().unwrap_or("").trim();
                    let name = format!("test_{tail}");
                    out.push(TestItem {
                        id: format!("{file}::{name}"),
                        name,
                        file: file.to_string(),
                        line: idx,
                        runner: "pytest".into(),
                        status: TestStatus::Unknown,
                    });
                }
            }
        }
        "go" => {
            for (idx, line) in lines.iter().enumerate() {
                let t = line.trim();
                if let Some(rest) = t.strip_prefix("func Test") {
                    let tail = rest.split('(').next().unwrap_or("").trim();
                    let name = format!("Test{tail}");
                    out.push(TestItem {
                        id: format!("{file}::{name}"),
                        name,
                        file: file.to_string(),
                        line: idx,
                        runner: "go".into(),
                        status: TestStatus::Unknown,
                    });
                }
            }
        }
        _ => {}
    }
    out
}

/// Parse LCOV (`SF:` / `DA:<line>,<hits>` / `end_of_record`) coverage reports.
pub fn parse_lcov(text: &str) -> HashMap<String, Vec<(usize, u64)>> {
    let mut map: HashMap<String, Vec<(usize, u64)>> = HashMap::new();
    let mut current_file: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(sf) = trimmed.strip_prefix("SF:") {
            current_file = Some(sf.trim().to_string());
        } else if let Some(da) = trimmed.strip_prefix("DA:") {
            if let Some(file) = &current_file
                && let Some((ln_s, hits_s)) = da.split_once(',')
                && let (Ok(ln), Ok(hits)) =
                    (ln_s.trim().parse::<usize>(), hits_s.trim().parse::<u64>())
            {
                map.entry(file.clone()).or_default().push((ln, hits));
            }
        } else if trimmed == "end_of_record" {
            current_file = None;
        }
    }
    map
}
