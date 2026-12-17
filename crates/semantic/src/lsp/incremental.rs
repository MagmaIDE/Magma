//! Incremental `textDocument/didChange` diff computation in LSP UTF-16
//! line/character coordinates.

/// One incremental LSP `TextDocumentContentChangeEvent` range edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextChange {
    pub start_line: u32,
    pub start_char: u32,
    pub end_line: u32,
    pub end_char: u32,
    pub text: String,
}

/// Compute a minimal single-range incremental edit transforming `old` into
/// `new`.  Returns `None` when the two strings are identical.
pub fn compute_incremental_change(old: &str, new: &str) -> Option<TextChange> {
    if old == new {
        return None;
    }

    let old_bytes = old.as_bytes();
    let new_bytes = new.as_bytes();

    // Common prefix (clamped to a valid UTF-8 char boundary).
    let mut prefix = 0usize;
    let min_len = old_bytes.len().min(new_bytes.len());
    while prefix < min_len && old_bytes[prefix] == new_bytes[prefix] {
        prefix += 1;
    }
    while prefix > 0 && (!old.is_char_boundary(prefix) || !new.is_char_boundary(prefix)) {
        prefix -= 1;
    }

    // Common suffix after `prefix` (clamped to a valid UTF-8 char boundary).
    let mut old_end = old_bytes.len();
    let mut new_end = new_bytes.len();
    while old_end > prefix && new_end > prefix && old_bytes[old_end - 1] == new_bytes[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }
    while old_end < old_bytes.len() && !old.is_char_boundary(old_end) {
        old_end += 1;
        new_end += 1;
    }
    while new_end < new_bytes.len() && !new.is_char_boundary(new_end) {
        old_end += 1;
        new_end += 1;
    }

    let (start_line, start_char) = utf16_position(old, prefix);
    let (end_line, end_char) = utf16_position(old, old_end);

    Some(TextChange {
        start_line,
        start_char,
        end_line,
        end_char,
        text: new[prefix..new_end].to_string(),
    })
}

fn utf16_position(text: &str, byte_offset: usize) -> (u32, u32) {
    let clamped = byte_offset.min(text.len());
    let mut line = 0u32;
    let mut col_utf16 = 0u32;
    for ch in text[..clamped].chars() {
        if ch == '\n' {
            line += 1;
            col_utf16 = 0;
        } else {
            col_utf16 += ch.len_utf16() as u32;
        }
    }
    (line, col_utf16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_strings_produce_no_change() {
        assert_eq!(compute_incremental_change("abc\ndef", "abc\ndef"), None);
    }

    #[test]
    fn single_line_insert_and_delete() {
        let ins = compute_incremental_change("let x = 1;", "let xy = 1;").unwrap();
        assert_eq!(ins.start_line, 0);
        assert_eq!(ins.start_char, 5);
        assert_eq!(ins.end_line, 0);
        assert_eq!(ins.end_char, 5);
        assert_eq!(ins.text, "y");

        let del = compute_incremental_change("let xy = 1;", "let x = 1;").unwrap();
        assert_eq!((del.start_line, del.start_char, del.end_line, del.end_char), (0, 5, 0, 6));
        assert_eq!(del.text, "");
    }

    #[test]
    fn multiline_replacement_tracks_utf16_columns() {
        let old = "a😀b\nsecond\nthird";
        let new = "a😀b\nSECOND\nthird";
        let ch = compute_incremental_change(old, new).unwrap();
        assert_eq!(ch.start_line, 1);
        assert_eq!(ch.start_char, 0);
        assert_eq!(ch.end_line, 1);
        assert_eq!(ch.end_char, 6);
        assert_eq!(ch.text, "SECOND");
    }
}
