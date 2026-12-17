//! Code coverage parsers (LCOV and llvm-cov JSON) and per-line hit lookup.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileCoverage {
    pub path: String,
    /// 1-based line number → execution count (0 = executable but uncovered).
    pub lines: BTreeMap<usize, u64>,
}

impl FileCoverage {
    pub fn summary(&self) -> (usize, usize, f64) {
        let total = self.lines.len();
        let covered = self.lines.values().filter(|&&c| c > 0).count();
        let pct = if total == 0 {
            100.0
        } else {
            (covered as f64 / total as f64) * 100.0
        };
        (covered, total, pct)
    }
}

#[derive(Debug, Clone, Default)]
pub struct CoverageReport {
    pub files: HashMap<String, FileCoverage>,
}

impl CoverageReport {
    pub fn clear(&mut self) {
        self.files.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Parse standard LCOV (`SF:<path>`, `DA:<line>,<hits>`, `end_of_record`).
    pub fn parse_lcov(text: &str) -> Self {
        let mut files: HashMap<String, FileCoverage> = HashMap::new();
        let mut current: Option<FileCoverage> = None;

        for raw in text.lines() {
            let line = raw.trim();
            if let Some(path) = line.strip_prefix("SF:") {
                current = Some(FileCoverage {
                    path: path.trim().to_string(),
                    lines: BTreeMap::new(),
                });
            } else if let Some(rest) = line.strip_prefix("DA:") {
                if let Some(fc) = current.as_mut() {
                    let mut parts = rest.split(',');
                    if let (Some(ln), Some(hits)) = (parts.next(), parts.next())
                        && let (Ok(l), Ok(h)) = (ln.trim().parse::<usize>(), hits.trim().parse::<u64>())
                    {
                        *fc.lines.entry(l).or_insert(0) += h;
                    }
                }
            } else if line == "end_of_record"
                && let Some(fc) = current.take()
            {
                files.insert(fc.path.clone(), fc);
            }
        }
        if let Some(fc) = current {
            files.insert(fc.path.clone(), fc);
        }
        Self { files }
    }

    /// Parse `llvm-cov export` JSON (`data[0].files[].{filename, segments}`).
    pub fn parse_llvm_cov_json(text: &str) -> Result<Self, String> {
        let root: Value =
            serde_json::from_str(text).map_err(|e| format!("invalid llvm-cov json: {e}"))?;
        let mut files = HashMap::new();
        let Some(data) = root.get("data").and_then(Value::as_array) else {
            return Ok(Self { files });
        };
        for entry in data {
            let Some(arr) = entry.get("files").and_then(Value::as_array) else {
                continue;
            };
            for file in arr {
                let Some(path) = file.get("filename").and_then(Value::as_str) else {
                    continue;
                };
                let mut lines = BTreeMap::new();
                if let Some(segs) = file.get("segments").and_then(Value::as_array) {
                    for seg in segs {
                        if let Some(s) = seg.as_array()
                            && s.len() >= 4
                            && let (Some(line), Some(count), Some(has_count)) = (
                                s[0].as_u64(),
                                s[2].as_u64(),
                                s[3].as_bool(),
                            )
                            && has_count
                        {
                            let entry = lines.entry(line as usize).or_insert(0);
                            if count > *entry {
                                *entry = count;
                            }
                        }
                    }
                }
                files.insert(
                    path.to_string(),
                    FileCoverage {
                        path: path.to_string(),
                        lines,
                    },
                );
            }
        }
        Ok(Self { files })
    }

    pub fn file_for_path(&self, path: &str) -> Option<&FileCoverage> {
        if let Some(fc) = self.files.get(path) {
            return Some(fc);
        }
        let norm = path.replace('\\', "/");
        self.files
            .values()
            .find(|fc| norm.ends_with(&fc.path) || fc.path.ends_with(&norm))
    }

    pub fn line_hits(&self, path: &str, line_1based: usize) -> Option<u64> {
        self.file_for_path(path)?.lines.get(&line_1based).copied()
    }

    pub fn summary_for_path(&self, path: &str) -> (usize, usize, f64) {
        self.file_for_path(path)
            .map(FileCoverage::summary)
            .unwrap_or((0, 0, 0.0))
    }

    pub fn overall_summary(&self) -> (usize, usize, f64) {
        let mut covered = 0usize;
        let mut total = 0usize;
        for fc in self.files.values() {
            let (c, t, _) = fc.summary();
            covered += c;
            total += t;
        }
        let pct = if total == 0 {
            100.0
        } else {
            (covered as f64 / total as f64) * 100.0
        };
        (covered, total, pct)
    }

    pub fn render_text_report(&self) -> String {
        let mut rows: Vec<&FileCoverage> = self.files.values().collect();
        rows.sort_by(|a, b| a.path.cmp(&b.path));
        let (oc, ot, op) = self.overall_summary();
        let mut out = format!("Code Coverage Report — {oc}/{ot} lines ({op:.1}%)\n\n");
        for fc in rows {
            let (c, t, p) = fc.summary();
            out.push_str(&format!("{p:5.1}%  ({c}/{t})  {}\n", fc.path));
        }
        out
    }
}
