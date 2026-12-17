//! 3-way merge conflict parser and resolver (standard and diff3 markers).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeChoice {
    Ours,
    Theirs,
    Both,
    Base,
    Custom(String),
}

impl MergeChoice {
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "ours" | "current" => Some(Self::Ours),
            "theirs" | "incoming" => Some(Self::Theirs),
            "both" => Some(Self::Both),
            "base" | "ancestor" => Some(Self::Base),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictHunk {
    pub index: usize,
    /// 0-based start line of `<<<<<<<`.
    pub start_line: usize,
    /// 0-based end line (inclusive) of `>>>>>>>`.
    pub end_line: usize,
    pub ours_label: String,
    pub theirs_label: String,
    pub base: Option<String>,
    pub ours: String,
    pub theirs: String,
    pub resolution: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MergeDocument {
    lines: Vec<String>,
    trailing_newline: bool,
    pub hunks: Vec<ConflictHunk>,
}

impl MergeDocument {
    /// Parse `text` into a 3-way merge document, extracting all conflict hunks.
    pub fn parse(text: &str) -> Self {
        let trailing_newline = text.ends_with('\n');
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut hunks = Vec::new();
        let mut i = 0usize;

        while i < lines.len() {
            if let Some(ours_label) = lines[i].strip_prefix("<<<<<<<") {
                let start_line = i;
                let ours_label = ours_label.trim().to_string();
                let mut ours_lines = Vec::new();
                let mut base_lines: Option<Vec<String>> = None;
                let mut theirs_lines = Vec::new();
                let mut section = 0u8; // 0 = ours, 1 = base, 2 = theirs
                i += 1;
                let mut closed = None;
                while i < lines.len() {
                    if lines[i].starts_with("|||||||") && section == 0 {
                        section = 1;
                        base_lines = Some(Vec::new());
                    } else if lines[i].starts_with("=======") && section < 2 {
                        section = 2;
                    } else if let Some(theirs_label) = lines[i].strip_prefix(">>>>>>>") {
                        closed = Some((i, theirs_label.trim().to_string()));
                        break;
                    } else {
                        match section {
                            0 => ours_lines.push(lines[i].clone()),
                            1 => {
                                if let Some(b) = base_lines.as_mut() {
                                    b.push(lines[i].clone());
                                }
                            }
                            _ => theirs_lines.push(lines[i].clone()),
                        }
                    }
                    i += 1;
                }
                if let Some((end_line, theirs_label)) = closed {
                    let index = hunks.len();
                    hunks.push(ConflictHunk {
                        index,
                        start_line,
                        end_line,
                        ours_label,
                        theirs_label,
                        base: base_lines.map(|b| b.join("\n")),
                        ours: ours_lines.join("\n"),
                        theirs: theirs_lines.join("\n"),
                        resolution: None,
                    });
                }
            }
            i += 1;
        }

        Self {
            lines,
            trailing_newline,
            hunks,
        }
    }

    pub fn unresolved_count(&self) -> usize {
        self.hunks.iter().filter(|h| h.resolution.is_none()).count()
    }

    pub fn resolve_hunk(&mut self, index: usize, choice: MergeChoice) -> Result<(), String> {
        let hunk = self
            .hunks
            .get_mut(index)
            .ok_or_else(|| format!("conflict hunk {index} out of range"))?;
        let text = match choice {
            MergeChoice::Ours => hunk.ours.clone(),
            MergeChoice::Theirs => hunk.theirs.clone(),
            MergeChoice::Both => {
                if hunk.ours.is_empty() {
                    hunk.theirs.clone()
                } else if hunk.theirs.is_empty() {
                    hunk.ours.clone()
                } else {
                    format!("{}\n{}", hunk.ours, hunk.theirs)
                }
            }
            MergeChoice::Base => hunk.base.clone().unwrap_or_default(),
            MergeChoice::Custom(s) => s,
        };
        hunk.resolution = Some(text);
        Ok(())
    }

    pub fn resolve_all(&mut self, choice: MergeChoice) {
        for idx in 0..self.hunks.len() {
            let _ = self.resolve_hunk(idx, choice.clone());
        }
    }

    /// Render the merged document, replacing resolved hunks with their chosen
    /// text and preserving unresolved hunks verbatim.
    pub fn render(&self) -> String {
        let mut out_lines = Vec::new();
        let mut line_idx = 0usize;
        let mut hunk_idx = 0usize;

        while line_idx < self.lines.len() {
            if let Some(hunk) = self.hunks.get(hunk_idx)
                && line_idx == hunk.start_line
            {
                if let Some(resolved) = &hunk.resolution {
                    if !resolved.is_empty() {
                        for l in resolved.lines() {
                            out_lines.push(l.to_string());
                        }
                    }
                } else {
                    for l in &self.lines[hunk.start_line..=hunk.end_line] {
                        out_lines.push(l.clone());
                    }
                }
                line_idx = hunk.end_line + 1;
                hunk_idx += 1;
                continue;
            }
            out_lines.push(self.lines[line_idx].clone());
            line_idx += 1;
        }

        let mut joined = out_lines.join("\n");
        if self.trailing_newline && !joined.is_empty() {
            joined.push('\n');
        }
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_diff3_and_resolves_hunks() {
        let src = "top\n<<<<<<< HEAD\nours_line\n||||||| base\nbase_line\n=======\ntheirs_line\n>>>>>>> feat\nbottom\n";
        let mut doc = MergeDocument::parse(src);
        assert_eq!(doc.hunks.len(), 1);
        assert_eq!(doc.hunks[0].ours, "ours_line");
        assert_eq!(doc.hunks[0].base.as_deref(), Some("base_line"));
        assert_eq!(doc.hunks[0].theirs, "theirs_line");
        assert_eq!(doc.unresolved_count(), 1);

        doc.resolve_hunk(0, MergeChoice::Both).unwrap();
        assert_eq!(doc.unresolved_count(), 0);
        assert_eq!(doc.render(), "top\nours_line\ntheirs_line\nbottom\n");
    }
}
