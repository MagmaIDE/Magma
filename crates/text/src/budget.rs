//! Byte- and entry-bounded retention policy for transaction histories.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryBudget {
    pub max_entries: usize,
    pub max_bytes: usize,
    /// Minimum newest entries kept even if one payload exceeds `max_bytes`.
    pub min_entries: usize,
}

impl HistoryBudget {
    pub const UNDO_DEFAULT: Self = Self {
        max_entries: 10_000,
        max_bytes: 32 * 1024 * 1024,
        min_entries: 1,
    };

    pub const DOCUMENT_DEFAULT: Self = Self {
        max_entries: 4_096,
        max_bytes: 16 * 1024 * 1024,
        min_entries: 1,
    };

    pub fn should_evict(&self, entry_count: usize, total_bytes: usize) -> bool {
        entry_count > self.min_entries
            && (entry_count > self.max_entries || total_bytes > self.max_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::HistoryBudget;
    use crate::document::Document;
    use crate::transaction::TransactionBuilder;
    use crate::undo::UndoHistory;

    #[test]
    fn undo_history_evicts_oldest_when_byte_budget_exceeded() {
        let budget = HistoryBudget {
            max_entries: 100,
            max_bytes: 32,
            min_entries: 1,
        };
        let mut doc = Document::new();
        let mut undo = UndoHistory::with_budget(budget);

        let t1 = doc
            .commit(TransactionBuilder::new().insert(0, "0123456789abcdef"))
            .unwrap()
            .unwrap();
        undo.record(t1, 0, 16);
        assert_eq!(undo.total_bytes(), 16);

        let t2 = doc
            .commit(TransactionBuilder::new().insert(16, "0123456789abcdef"))
            .unwrap()
            .unwrap();
        undo.record(t2, 16, 32);
        assert_eq!(undo.total_bytes(), 32);

        let t3 = doc
            .commit(TransactionBuilder::new().insert(32, "0123456789abcdef"))
            .unwrap()
            .unwrap();
        undo.record(t3, 32, 48);
        assert!(undo.total_bytes() <= 32);
        assert_eq!(undo.len(), 2);
    }

    #[test]
    fn undo_history_keeps_min_entries_even_for_oversized_paste() {
        let budget = HistoryBudget {
            max_entries: 100,
            max_bytes: 8,
            min_entries: 1,
        };
        let mut doc = Document::new();
        let mut undo = UndoHistory::with_budget(budget);

        let big = doc
            .commit(TransactionBuilder::new().insert(0, "a-very-large-paste-payload"))
            .unwrap()
            .unwrap();
        undo.record(big, 0, 26);
        assert_eq!(undo.len(), 1);
        assert!(undo.can_undo());
    }

    #[test]
    fn document_history_evicts_by_bytes_and_invalidates_old_consumers() {
        let budget = HistoryBudget {
            max_entries: 100,
            max_bytes: 20,
            min_entries: 1,
        };
        let mut doc = Document::with_history_budget(budget);
        let r0 = doc.revision();

        doc.commit(TransactionBuilder::new().insert(0, "0123456789"))
            .unwrap();
        let r1 = doc.revision();
        doc.commit(TransactionBuilder::new().insert(10, "0123456789"))
            .unwrap();
        doc.commit(TransactionBuilder::new().insert(20, "0123456789"))
            .unwrap();

        assert!(doc.history_bytes() <= 20);
        assert!(doc.changes_since(r0).is_none());
        assert_eq!(doc.changes_since(r1).unwrap().len(), 2);
    }
}
