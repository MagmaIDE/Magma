//! Server hover Markdown → presentation lines for the hover card.
//!
//! The card renders a flat list of tagged lines, so block structure is
//! encoded in the kinds: `code` (one source line, consecutive lines form one
//! block), `heading`, `text` (a whole paragraph — soft-wrapped source lines
//! are joined), `bullet`, `rule`, and `gap` (vertical space between blocks).

use crate::state::HoverLine;

fn line(kind: &str, text: impl Into<String>) -> HoverLine {
    HoverLine {
        kind: kind.into(),
        text: text.into(),
    }
}

/// Strip inline Markdown so prose reads cleanly: code spans and emphasis
/// lose their markers, links keep their label, escapes resolve.  Markers
/// inside words survive, so `snake_case` and `a*b` stay intact.
pub fn clean_inline(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if i + 1 < chars.len() && chars[i + 1].is_ascii_punctuation() => {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            '`' => {}
            '[' => {
                // [label](target) → label
                if let Some(close) = chars[i..].iter().position(|&c| c == ']')
                    && chars.get(i + close + 1) == Some(&'(')
                    && let Some(end) = chars[i + close..].iter().position(|&c| c == ')')
                {
                    let label: String = chars[i + 1..i + close].iter().collect();
                    out.push_str(&clean_inline(&label));
                    i += close + end + 1;
                    continue;
                }
                out.push(c);
            }
            '*' | '_' => {
                let mut run = 1;
                while chars.get(i + run) == Some(&c) {
                    run += 1;
                }
                let before = word(i.checked_sub(1).and_then(|p| chars.get(p)));
                let after = word(chars.get(i + run));
                // An emphasis marker touches a word on one side only; a
                // marker between two word characters is part of the text.
                if before && after {
                    out.extend(std::iter::repeat_n(c, run));
                }
                i += run;
                continue;
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

fn push_gap(out: &mut Vec<HoverLine>) {
    if out.last().is_some_and(|l| l.kind != "gap") {
        out.push(line("gap", ""));
    }
}

/// Flatten a server hover Markdown response into tagged lines.
pub fn parse_hover_markdown(contents: &str) -> Vec<HoverLine> {
    let mut out: Vec<HoverLine> = Vec::new();
    let mut paragraph = String::new();
    let mut in_code = false;

    let flush = |out: &mut Vec<HoverLine>, paragraph: &mut String| {
        if !paragraph.is_empty() {
            out.push(line("text", clean_inline(paragraph.trim())));
            paragraph.clear();
        }
    };

    for raw in contents.lines() {
        let trimmed = raw.trim_end();
        let lead = trimmed.trim_start();
        if lead.starts_with("```") {
            flush(&mut out, &mut paragraph);
            push_gap(&mut out);
            in_code = !in_code;
            continue;
        }
        if in_code {
            out.push(line("code", trimmed.replace('\t', "    ")));
            continue;
        }
        if lead.is_empty() {
            flush(&mut out, &mut paragraph);
            push_gap(&mut out);
            continue;
        }
        if lead.chars().all(|c| c == '-' || c == '*' || c == '_') && lead.len() >= 3 {
            flush(&mut out, &mut paragraph);
            push_gap(&mut out);
            out.push(line("rule", ""));
            push_gap(&mut out);
            continue;
        }
        if lead.starts_with('#') {
            flush(&mut out, &mut paragraph);
            push_gap(&mut out);
            out.push(line(
                "heading",
                clean_inline(lead.trim_start_matches('#').trim()),
            ));
            continue;
        }
        if let Some(rest) = lead
            .strip_prefix("- ")
            .or_else(|| lead.strip_prefix("* "))
            .or_else(|| lead.strip_prefix("+ "))
        {
            flush(&mut out, &mut paragraph);
            out.push(line("bullet", clean_inline(rest.trim())));
            continue;
        }
        // Indented continuation of a bullet joins the bullet's text.
        if raw.starts_with("  ")
            && paragraph.is_empty()
            && let Some(last) = out.last_mut()
            && last.kind == "bullet"
        {
            last.text.push(' ');
            last.text.push_str(&clean_inline(lead));
            continue;
        }
        if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        paragraph.push_str(lead);
    }
    flush(&mut out, &mut paragraph);

    while out.first().is_some_and(|l| l.kind == "gap") {
        out.remove(0);
    }
    while out
        .last()
        .is_some_and(|l| l.kind == "gap" || l.kind == "rule")
    {
        out.pop();
    }
    out
}
