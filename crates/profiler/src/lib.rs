//! Profiling flamegraph and code coverage model.

pub mod coverage;
pub mod flamegraph;

pub use coverage::{CoverageReport, FileCoverage};
pub use flamegraph::{FlameNode, ProfileReport};

#[derive(Debug, Default)]
pub struct ProfilerState {
    pub coverage: CoverageReport,
    pub last_profile: Option<ProfileReport>,
    pub show_coverage_gutter: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lcov_and_computes_summaries() {
        let lcov = "SF:src/main.rs\nDA:1,3\nDA:2,0\nDA:3,5\nend_of_record\n";
        let rep = CoverageReport::parse_lcov(lcov);
        assert_eq!(rep.line_hits("src/main.rs", 1), Some(3));
        assert_eq!(rep.line_hits("src/main.rs", 2), Some(0));
        let (cov, tot, pct) = rep.summary_for_path("/repo/src/main.rs");
        assert_eq!((cov, tot), (2, 3));
        assert!((pct - 66.66).abs() < 0.1);
    }

    #[test]
    fn parses_llvm_cov_json() {
        let json = r#"{"data":[{"files":[{"filename":"src/lib.rs","segments":[[10,1,4,true],[12,1,0,true]]}]}]}"#;
        let rep = CoverageReport::parse_llvm_cov_json(json).unwrap();
        assert_eq!(rep.line_hits("src/lib.rs", 10), Some(4));
        assert_eq!(rep.line_hits("src/lib.rs", 12), Some(0));
    }

    #[test]
    fn parses_folded_stacks_and_ranks_hotspots() {
        let folded = "main;parse;lex 60\nmain;parse;ast 30\nmain;emit 10\n";
        let prof = ProfileReport::parse_folded_stacks("cpu", folded);
        assert_eq!(prof.total_samples, 100);
        let top = prof.top_hotspots(2);
        assert_eq!(top[0].0, "lex");
        assert_eq!(top[0].1, 60);
        assert!((top[0].2 - 60.0).abs() < 0.01);
        assert_eq!(top[1].0, "ast");
    }
}
