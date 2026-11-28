//! Async project-wide search on the background pool.
//!
//! Scans the active project's indexed files off the UI thread and streams
//! `Event::GrepResultsBatch` chunks back to the foreground, capped at
//! `QUICKFIX_MAX_RESULTS`.  Each new search bumps `ed.search.generation` and
//! uses the `"project-search"` coalesce key so stale scans drop cleanly.

use std::path::PathBuf;

use crate::project::Event;
use crate::runtime::{BackgroundEvent, Lane};
use crate::semantic::provider::DiagnosticSeverity;
use crate::state::Editor;
use crate::task::{QUICKFIX_MAX_RESULTS, QuickfixEntry, QuickfixList};

const BATCH_SIZE: usize = 64;
const MAX_FILE_BYTES: u64 = 1_000_000;

#[derive(Debug, Clone, Default)]
pub struct ProjectSearchOptions {
    pub pattern: String,
    pub regex: bool,
    pub include_glob: Option<String>,
    pub exclude_glob: Option<String>,
}

/// Start an asynchronous project-wide search.  Returns the search generation.
/// When no background pool is attached (e.g. headless tests), runs inline.
pub fn start_project_search(
    ed: &mut Editor,
    opts: ProjectSearchOptions,
) -> Result<u64, String> {
    let needle = opts.pattern.trim().to_string();
    if needle.is_empty() {
        return Err("Empty search pattern".into());
    }
    let Some(root) = ed.project_manager.project.root.clone() else {
        return Err("Open a project to search it.".into());
    };
    let matcher = Matcher::compile(&needle, opts.regex)?;
    let include = opts
        .include_glob
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(glob_to_regex)
        .transpose()?;
    let exclude = opts
        .exclude_glob
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(glob_to_regex)
        .transpose()?;

    let generation = ed.search.begin_project_search(&needle);
    ed.quickfix_focus = QuickfixList::Search;
    let files = ed.project_manager.project.files.clone();

    if let Some(bg) = ed.background.clone() {
        let sender = bg.sender.clone();
        bg.spawn_on(Lane::Indexing, Some("project-search"), move || {
            scan_files(
                &root,
                &files,
                &matcher,
                include.as_ref(),
                exclude.as_ref(),
                |batch| {
                    let _ = sender.send(BackgroundEvent::Project(Event::GrepResultsBatch {
                        generation,
                        entries: batch,
                    }));
                },
            );
            let _ = sender.send(BackgroundEvent::Project(Event::GrepDone { generation }));
        });
    } else {
        let mut all = Vec::new();
        scan_files(
            &root,
            &files,
            &matcher,
            include.as_ref(),
            exclude.as_ref(),
            |batch| all.extend(batch),
        );
        ed.search.set_results(all);
    }

    Ok(generation)
}

enum Matcher {
    Regex(regex::Regex),
    Plain {
        needle: String,
        needle_lower: String,
        smart_case: bool,
    },
}

impl Matcher {
    fn compile(pattern: &str, is_regex: bool) -> Result<Self, String> {
        let smart_case = !pattern.chars().any(char::is_uppercase);
        if is_regex {
            let pat = if smart_case {
                format!("(?i){pattern}")
            } else {
                pattern.to_string()
            };
            let re = regex::Regex::new(&pat).map_err(|e| format!("invalid regex: {e}"))?;
            Ok(Self::Regex(re))
        } else {
            Ok(Self::Plain {
                needle: pattern.to_string(),
                needle_lower: pattern.to_lowercase(),
                smart_case,
            })
        }
    }

    fn find_col(&self, line: &str) -> Option<usize> {
        match self {
            Self::Regex(re) => re.find(line).map(|m| m.start() + 1),
            Self::Plain {
                needle,
                needle_lower,
                smart_case,
            } => {
                if *smart_case {
                    line.to_lowercase().find(needle_lower).map(|i| i + 1)
                } else {
                    line.find(needle).map(|i| i + 1)
                }
            }
        }
    }
}

fn scan_files(
    root: &PathBuf,
    files: &[String],
    matcher: &Matcher,
    include: Option<&regex::Regex>,
    exclude: Option<&regex::Regex>,
    mut emit_batch: impl FnMut(Vec<QuickfixEntry>),
) {
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    let mut total = 0usize;

    'outer: for rel in files {
        if let Some(inc) = include
            && !inc.is_match(rel)
        {
            continue;
        }
        if let Some(exc) = exclude
            && exc.is_match(rel)
        {
            continue;
        }
        let path = root.join(rel);
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let filename = path.to_string_lossy().into_owned();
        for (i, line) in content.lines().enumerate() {
            if let Some(col) = matcher.find_col(line) {
                batch.push(QuickfixEntry {
                    filename: filename.clone(),
                    line: i + 1,
                    col,
                    message: line.trim().to_string(),
                    severity: DiagnosticSeverity::Info,
                });
                total += 1;
                if batch.len() >= BATCH_SIZE {
                    emit_batch(std::mem::take(&mut batch));
                }
                if total >= QUICKFIX_MAX_RESULTS {
                    break 'outer;
                }
            }
        }
    }

    if !batch.is_empty() {
        emit_batch(batch);
    }
}

/// Convert a simple file glob (`*.rs`, `src/**/*.ts`) to a regex.
fn glob_to_regex(glob: &str) -> Result<regex::Regex, String> {
    let mut out = String::from("^");
    let mut chars = glob.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => {
                if chars.peek() == Some(&'*') {
                    chars.next();
                    if chars.peek() == Some(&'/') {
                        chars.next();
                        out.push_str("(?:.*/)?");
                    } else {
                        out.push_str(".*");
                    }
                } else {
                    out.push_str("[^/]*");
                }
            }
            '?' => out.push_str("[^/]"),
            '.' | '+' | '(' | ')' | '|' | '^' | '$' | '[' | ']' | '{' | '}' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push('$');
    regex::Regex::new(&out).map_err(|e| format!("invalid glob `{glob}`: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matches_extensions_and_subpaths() {
        let rs = glob_to_regex("*.rs").unwrap();
        assert!(rs.is_match("main.rs"));
        assert!(!rs.is_match("src/main.rs"));

        let deep = glob_to_regex("src/**/*.rs").unwrap();
        assert!(deep.is_match("src/main.rs"));
        assert!(deep.is_match("src/a/b/main.rs"));
        assert!(!deep.is_match("tests/main.rs"));
    }

    #[test]
    fn matcher_smart_case_and_regex() {
        let plain = Matcher::compile("hello", false).unwrap();
        assert_eq!(plain.find_col("  Hello world"), Some(3));

        let exact = Matcher::compile("Hello", false).unwrap();
        assert_eq!(exact.find_col("  hello world"), None);
        assert_eq!(exact.find_col("  Hello world"), Some(3));

        let re = Matcher::compile("fn\\s+\\w+", true).unwrap();
        assert_eq!(re.find_col("pub fn foo()"), Some(5));
    }
}
