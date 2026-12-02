//! Rich Markdown block parser for Magma's native Slint preview pane.
//!
//! Produces typed blocks for headings, paragraphs, bullets, ordered lists,
//! task checkboxes, blockquotes, GitHub-style callouts (`[!NOTE]`…), fenced
//! code & Mermaid blocks, horizontal rules, and pipe tables — plus clickable
//! link metadata extracted from each block.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownLink {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownBlock {
    /// `"heading"`, `"paragraph"`, `"code"`, `"mermaid"`, `"bullet"`, `"ordered"`,
    /// `"task"`, `"quote"`, `"callout"`, `"rule"`, `"table-header"`, `"table-row"`.
    pub kind: String,
    /// Heading level (1..=6), task checked flag (0/1), or table row index (for zebra striping).
    pub level: u8,
    /// Language tag (code/mermaid), callout kind (`note`/`tip`/`important`/`warning`/`caution`),
    /// or ordered list marker (`"1."`).
    pub lang: String,
    pub text: String,
    pub cells: Vec<String>,
    pub links: Vec<MarkdownLink>,
}

impl MarkdownBlock {
    fn simple(kind: &str, text: String, links: Vec<MarkdownLink>) -> Self {
        MarkdownBlock {
            kind: kind.into(),
            level: 0,
            lang: String::new(),
            text,
            cells: Vec::new(),
            links,
        }
    }
}

pub fn parse_markdown_blocks(md: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let mut in_code: Option<(String, usize)> = None;
    let mut code_buf = String::new();
    let mut para_buf = String::new();
    let lines: Vec<&str> = md.lines().collect();

    let flush_para = |para: &mut String, out: &mut Vec<MarkdownBlock>| {
        if !para.trim().is_empty() {
            let (text, links) = clean_inline_with_links(para.trim());
            out.push(MarkdownBlock::simple("paragraph", text, links));
            para.clear();
        }
    };

    let mut idx = 0usize;
    while idx < lines.len() {
        let line = lines[idx];
        idx += 1;
        let trimmed = line.trim_start();

        if let Some((lang, fence_len)) = &in_code {
            let bt = trimmed.bytes().take_while(|&b| b == b'`').count();
            if bt >= *fence_len && trimmed[bt..].trim().is_empty() {
                let kind = if lang == "mermaid" { "mermaid" } else { "code" };
                blocks.push(MarkdownBlock {
                    kind: kind.into(),
                    level: 0,
                    lang: lang.clone(),
                    text: code_buf.trim_end().to_string(),
                    cells: Vec::new(),
                    links: Vec::new(),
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

        let bt = trimmed.bytes().take_while(|&b| b == b'`').count();
        if bt >= 3 {
            flush_para(&mut para_buf, &mut blocks);
            let lang = trimmed[bt..].trim().to_ascii_lowercase();
            in_code = Some((lang, bt));
            continue;
        }

        let t = trimmed.trim_end();
        if t.is_empty() {
            flush_para(&mut para_buf, &mut blocks);
            continue;
        }

        // Pipe table: header row followed by a `|---|` separator row
        if t.contains('|') && idx < lines.len() && is_table_separator(lines[idx].trim()) {
            flush_para(&mut para_buf, &mut blocks);
            let (cells, links) = split_md_table_row(t);
            blocks.push(MarkdownBlock {
                kind: "table-header".into(),
                level: 0,
                lang: String::new(),
                text: String::new(),
                cells,
                links,
            });
            idx += 1;
            let mut row_idx: u8 = 0;
            while idx < lines.len() {
                let row_line = lines[idx].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                let (cells, links) = split_md_table_row(row_line);
                blocks.push(MarkdownBlock {
                    kind: "table-row".into(),
                    level: row_idx % 2,
                    lang: String::new(),
                    text: String::new(),
                    cells,
                    links,
                });
                row_idx = row_idx.wrapping_add(1);
                idx += 1;
            }
            continue;
        }

        // Horizontal rule
        if matches!(t, "---" | "***" | "___")
            || (t.len() >= 3 && (t.bytes().all(|b| b == b'-') || t.bytes().all(|b| b == b'*')))
        {
            flush_para(&mut para_buf, &mut blocks);
            blocks.push(MarkdownBlock::simple("rule", String::new(), Vec::new()));
            continue;
        }

        // Heading
        let hashes = t.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) && t.as_bytes().get(hashes) == Some(&b' ') {
            flush_para(&mut para_buf, &mut blocks);
            let (text, links) = clean_inline_with_links(t[hashes + 1..].trim());
            blocks.push(MarkdownBlock {
                kind: "heading".into(),
                level: hashes as u8,
                lang: String::new(),
                text,
                cells: Vec::new(),
                links,
            });
            continue;
        }

        // Blockquote or GitHub Callout (> [!NOTE], > [!TIP], > [!IMPORTANT], > [!WARNING], > [!CAUTION])
        if let Some(quote) = t.strip_prefix("> ").or_else(|| (t == ">").then_some("")) {
            flush_para(&mut para_buf, &mut blocks);
            let qtrim = quote.trim();
            if let Some(callout_kind) = parse_callout_tag(qtrim) {
                let mut body_parts = Vec::new();
                while idx < lines.len() {
                    let next = lines[idx].trim();
                    if let Some(more) = next
                        .strip_prefix("> ")
                        .or_else(|| (next == ">").then_some(""))
                    {
                        if !more.trim().is_empty() {
                            body_parts.push(more.trim());
                        }
                        idx += 1;
                    } else {
                        break;
                    }
                }
                let (text, links) = clean_inline_with_links(&body_parts.join(" "));
                blocks.push(MarkdownBlock {
                    kind: "callout".into(),
                    level: 0,
                    lang: callout_kind.into(),
                    text,
                    cells: Vec::new(),
                    links,
                });
            } else {
                let (text, links) = clean_inline_with_links(qtrim);
                blocks.push(MarkdownBlock::simple("quote", text, links));
            }
            continue;
        }

        // Task list (- [x] / - [ ]) or Bullet list (- / * / +)
        if let Some(item) = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("+ "))
        {
            flush_para(&mut para_buf, &mut blocks);
            let itrim = item.trim();
            if let Some(rest) = itrim
                .strip_prefix("[x] ")
                .or_else(|| itrim.strip_prefix("[X] "))
            {
                let (text, links) = clean_inline_with_links(rest.trim());
                blocks.push(MarkdownBlock {
                    kind: "task".into(),
                    level: 1,
                    lang: String::new(),
                    text,
                    cells: Vec::new(),
                    links,
                });
            } else if let Some(rest) = itrim.strip_prefix("[ ] ") {
                let (text, links) = clean_inline_with_links(rest.trim());
                blocks.push(MarkdownBlock {
                    kind: "task".into(),
                    level: 0,
                    lang: String::new(),
                    text,
                    cells: Vec::new(),
                    links,
                });
            } else {
                let (text, links) = clean_inline_with_links(itrim);
                blocks.push(MarkdownBlock::simple("bullet", text, links));
            }
            continue;
        }

        // Ordered list (1. item, 2. item)
        if let Some((marker, rest)) = split_ordered_item(t) {
            flush_para(&mut para_buf, &mut blocks);
            let (text, links) = clean_inline_with_links(rest);
            blocks.push(MarkdownBlock {
                kind: "ordered".into(),
                level: 0,
                lang: marker,
                text,
                cells: Vec::new(),
                links,
            });
            continue;
        }

        if !para_buf.is_empty() {
            para_buf.push(' ');
        }
        para_buf.push_str(t);
    }

    if let Some((lang, _)) = in_code {
        let kind = if lang == "mermaid" { "mermaid" } else { "code" };
        blocks.push(MarkdownBlock {
            kind: kind.into(),
            level: 0,
            lang,
            text: code_buf.trim_end().to_string(),
            cells: Vec::new(),
            links: Vec::new(),
        });
    }
    flush_para(&mut para_buf, &mut blocks);
    blocks
}

fn parse_callout_tag(s: &str) -> Option<&'static str> {
    match s.to_ascii_uppercase().as_str() {
        "[!NOTE]" => Some("note"),
        "[!TIP]" => Some("tip"),
        "[!IMPORTANT]" => Some("important"),
        "[!WARNING]" => Some("warning"),
        "[!CAUTION]" => Some("caution"),
        _ => None,
    }
}

fn split_ordered_item(line: &str) -> Option<(String, &str)> {
    let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let rest = &line[digits..];
    let after = rest.strip_prefix(". ")?;
    Some((format!("{}.", &line[..digits]), after.trim()))
}

fn is_table_separator(line: &str) -> bool {
    if !line.contains('-') || !line.contains('|') {
        return false;
    }
    line.chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_md_table_row(line: &str) -> (Vec<String>, Vec<MarkdownLink>) {
    let trimmed = line.trim().trim_start_matches('|').trim_end_matches('|');
    let mut cells = Vec::new();
    let mut links = Vec::new();
    for raw in trimmed.split('|') {
        let (clean, mut cell_links) = clean_inline_with_links(raw.trim());
        cells.push(clean);
        links.append(&mut cell_links);
    }
    (cells, links)
}

fn clean_inline_with_links(input: &str) -> (String, Vec<MarkdownLink>) {
    let mut out = String::with_capacity(input.len());
    let mut links = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // Markdown link: [label](url)
        if chars[i] == '['
            && let Some(close_br) = chars[i + 1..].iter().position(|&c| c == ']')
        {
            let br_idx = i + 1 + close_br;
            if br_idx + 1 < chars.len()
                && chars[br_idx + 1] == '('
                && let Some(close_p) = chars[br_idx + 2..].iter().position(|&c| c == ')')
            {
                let label: String = chars[i + 1..br_idx].iter().collect();
                let url: String = chars[br_idx + 2..br_idx + 2 + close_p].iter().collect();
                out.push_str(&label);
                if !url.is_empty() {
                    links.push(MarkdownLink {
                        label: if label.is_empty() { url.clone() } else { label },
                        url,
                    });
                }
                i = br_idx + 2 + close_p + 1;
                continue;
            }
        }
        // Bare http(s):// URL
        if chars[i] == 'h' {
            let rest: String = chars[i..].iter().collect();
            if rest.starts_with("https://") || rest.starts_with("http://") {
                let end = rest
                    .find(|c: char| {
                        c.is_whitespace() || matches!(c, ')' | ']' | '>' | ',' | '"' | '\'')
                    })
                    .unwrap_or(rest.len());
                let url = rest[..end].trim_end_matches('.');
                if url.len() > 8 {
                    let short = url
                        .trim_start_matches("https://")
                        .trim_start_matches("http://");
                    links.push(MarkdownLink {
                        label: short.to_string(),
                        url: url.to_string(),
                    });
                    out.push_str(url);
                    i += url.chars().count();
                    continue;
                }
            }
        }
        // Strip ** / __ / ~~ / ` formatting tokens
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
    (out, links)
}
