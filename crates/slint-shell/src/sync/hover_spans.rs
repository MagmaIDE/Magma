//! Syntax-coloured segments for hover code lines.

/// Split `text` into (segment, face) pieces covering it completely; `None`
/// face means default text colour.  Ranges must be sorted by start.
pub fn split_spans(text: &str, ranges: &[(usize, usize, String)]) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let mut at = 0;
    for (start, end, face) in ranges {
        let (start, end) = ((*start).min(text.len()), (*end).min(text.len()));
        if start < at
            || end <= start
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            continue;
        }
        if start > at {
            out.push((text[at..start].to_string(), None));
        }
        out.push((text[start..end].to_string(), Some(face.clone())));
        at = end;
    }
    if at < text.len() {
        out.push((text[at..].to_string(), None));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(s: usize, e: usize, f: &str) -> (usize, usize, String) {
        (s, e, f.to_string())
    }

    #[test]
    fn covers_text_with_plain_gaps() {
        let spans = split_spans("fn main", &[r(0, 2, "keyword-face")]);
        assert_eq!(
            spans,
            vec![
                ("fn".to_string(), Some("keyword-face".to_string())),
                (" main".to_string(), None)
            ]
        );
    }

    #[test]
    fn no_ranges_yields_one_plain_span() {
        assert_eq!(split_spans("abc", &[]), vec![("abc".to_string(), None)]);
    }

    #[test]
    fn overlapping_and_mid_char_ranges_are_skipped() {
        let spans = split_spans("aé b", &[r(0, 2, "x"), r(1, 3, "y"), r(10, 12, "z")]);
        let joined: String = spans.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(joined, "aé b");
    }
}
