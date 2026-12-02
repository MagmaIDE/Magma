//! Scheduled tree-sitter parsing — keeps per-buffer trees fresh on the
//! lane scheduler so highlight queries reuse them instead of parsing
//! inline on the interactive path.
//!
//! Ownership: parsed trees cross from the lane job to the foreground
//! through a bounded handoff store (8 entries, oldest dropped); the
//! `TsTreeReady` event tells the foreground to pick up any entry whose
//! revision still matches its buffer.  Stale trees are dropped, never
//! applied (rework.md §2).
//!
//! The parse reads an O(1) rope snapshot (ropey shares nodes on clone) —
//! never a whole-document String, and never under the buffer lock.  When
//! the cached tree's base plus exactly one pending edit is available, the
//! reparse is incremental; everything else reparses from scratch.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use super::ts_registry::TsTreeState;

const HANDOFF_CAP: usize = 8;

type HandoffEntry = (usize, u64, u64, tree_sitter::Tree);

static HANDOFF: LazyLock<Mutex<VecDeque<HandoffEntry>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));

/// Active in-flight parse cancellation flag per buffer.  Scheduling a newer
/// parse flips the previous flag so tree-sitter aborts superseded work.
static ACTIVE_CANCELS: LazyLock<Mutex<HashMap<usize, Arc<AtomicBool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn begin_parse_cancel(buf_key: usize) -> Arc<AtomicBool> {
    let next = Arc::new(AtomicBool::new(false));
    let mut map = ACTIVE_CANCELS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(prev) = map.insert(buf_key, next.clone()) {
        prev.store(true, Ordering::Relaxed);
    }
    next
}

fn rope_point(rope: &text::rope::Rope, byte_offset: usize) -> tree_sitter::Point {
    let clamped = byte_offset.min(rope.len());
    let row = rope.line_of(clamped);
    let col = clamped.saturating_sub(rope.line_start_offset(row).unwrap_or(0));
    tree_sitter::Point::new(row, col)
}

/// Reconstruct the exact sequence of `tree_sitter::InputEdit`s covering one or
/// more committed transactions by rewinding a cheap O(1) rope clone to the
/// pre-transaction state and replaying each transaction's edits from end to
/// start so pre-transaction coordinates stay valid.
pub fn build_input_edits(
    post_rope: &text::rope::Rope,
    txns: &[text::transaction::EditTransaction],
) -> Option<Vec<tree_sitter::InputEdit>> {
    if txns.is_empty() {
        return None;
    }
    let mut scratch = post_rope.clone();
    for txn in txns.iter().rev() {
        for edit in txn.inverse_edits().into_iter().rev() {
            let start = edit.start();
            let end = edit.end();
            if start > end || end > scratch.len() {
                return None;
            }
            if start < end {
                scratch.delete(start, end);
            }
            if !edit.inserted_text.is_empty() {
                scratch.insert(start, &edit.inserted_text);
            }
        }
    }

    let mut out = Vec::with_capacity(txns.iter().map(|t| t.edits.len()).sum());
    for txn in txns {
        for ce in txn.edits.iter().rev() {
            let start = ce.edit.start();
            let old_end = ce.edit.end();
            if start > old_end || old_end > scratch.len() {
                return None;
            }
            let start_position = rope_point(&scratch, start);
            let old_end_position = rope_point(&scratch, old_end);
            if start < old_end {
                scratch.delete(start, old_end);
            }
            if !ce.edit.inserted_text.is_empty() {
                scratch.insert(start, &ce.edit.inserted_text);
            }
            let new_end = start + ce.edit.inserted_len();
            let new_end_position = rope_point(&scratch, new_end);
            out.push(tree_sitter::InputEdit {
                start_byte: start,
                old_end_byte: old_end,
                new_end_byte: new_end,
                start_position,
                old_end_position,
                new_end_position,
            });
        }
    }
    Some(out)
}

/// Schedule a parse for `buf_key` if a grammar is registered for it.
pub fn schedule_tree_update(ed: &mut crate::state::Editor, buf_key: usize) {
    let Some(lang) = ed.ts_languages.get(&buf_key).cloned() else {
        return;
    };
    let Some(arc) = ed.buffers.get(buf_key).cloned() else {
        return;
    };
    let Some(bg) = ed.background.clone() else {
        return;
    };
    let sender = bg.sender.clone();
    // Snapshot under the lock, parse outside it: a rope clone shares the
    // rope's nodes (O(1)), so the old whole-document copy — taken under the
    // buffer mutex, per keystroke batch — is gone.  The incremental base is
    // captured here because `txns_since` and the line index need the live
    // buffer.
    let (revision, txn_seq, rope, base) = {
        let buf = arc.lock().unwrap_or_else(|e| e.into_inner());
        let revision = buf.revision();
        let txn_seq = buf.txn_seq();
        let rope = buf.rope_handle().clone();
        let base = ed.ts_trees.get(&buf_key).and_then(|state| {
            let expected = txn_seq.checked_sub(state.txn_seq)?;
            if state.revision > revision || expected == 0 {
                return None;
            }
            let txns = buf.txns_since(state.txn_seq);
            if txns.len() as u64 != expected {
                return None;
            }
            Some((state.tree.clone(), txns))
        });
        (revision, txn_seq, rope, base)
    };
    let coalesce = format!("ts-{buf_key}");
    let cancel = begin_parse_cancel(buf_key);
    // Lane P1, coalesced per buffer: typing past a queued or in-flight parse
    // cancels it immediately.
    bg.spawn_on(
        crate::runtime::Lane::Foreground,
        Some(&coalesce),
        move || {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let tree = match base {
                Some((mut old_tree, txns)) => {
                    if let Some(edits) = build_input_edits(&rope, &txns) {
                        for edit in &edits {
                            old_tree.edit(edit);
                        }
                        super::ts_registry::parse_rope_cancellable(
                            &lang,
                            &rope,
                            Some(&old_tree),
                            Some(&cancel),
                        )
                    } else {
                        super::ts_registry::parse_rope_cancellable(
                            &lang,
                            &rope,
                            None,
                            Some(&cancel),
                        )
                    }
                }
                None => {
                    super::ts_registry::parse_rope_cancellable(&lang, &rope, None, Some(&cancel))
                }
            };
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let Some(tree) = tree else {
                return;
            };
            {
                let mut handoff = HANDOFF.lock().unwrap_or_else(|e| e.into_inner());
                handoff.push_back((buf_key, revision, txn_seq, tree));
                while handoff.len() > HANDOFF_CAP {
                    handoff.pop_front();
                }
            }
            logging::LogErr::log_warn(
                sender.send(crate::runtime::BackgroundEvent::TsTreeReady { buf_key, revision }),
            );
        },
    );
}

/// Move any parsed tree matching a live buffer revision into the
/// editor's tree cache.  A `ts-tree-updated` event follows so Janet can
/// re-highlight from the fresh tree — once per completed parse batch,
/// never per keystroke (the buffer-changed handler must not re-highlight
/// synchronously; that was the TAB/typing stall).
pub fn take_ready_tree(ed: &mut crate::state::Editor, buf_key: usize, revision: u64) {
    let mut handoff = HANDOFF.lock().unwrap_or_else(|e| e.into_inner());
    let current = ed
        .buffers
        .get(buf_key)
        .map(|a| a.lock().unwrap_or_else(|e| e.into_inner()).revision());
    let mut picked_tree = false;
    let mut kept = VecDeque::new();
    while let Some((k, rev, seq, tree)) = handoff.pop_front() {
        if k == buf_key && rev == revision && current == Some(revision) {
            ed.ts_trees.insert(
                buf_key,
                TsTreeState {
                    tree,
                    revision,
                    txn_seq: seq,
                },
            );
            picked_tree = true;
        } else {
            kept.push_back((k, rev, seq, tree));
        }
    }
    *handoff = kept;
    if picked_tree {
        let mut data = std::collections::HashMap::new();
        data.insert("buffer-id".to_string(), buf_key.to_string());
        ed.events.emit("ts-tree-updated", data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_engine::Buffer;

    #[test]
    fn build_input_edits_handles_multiple_typing_transactions() {
        let mut buf = Buffer::from_string(id::BufferId(1), "test.rs", "fn a() {}\n");
        let base_seq = buf.txn_seq();
        buf.insert(4, "b");
        buf.insert(5, "\n    ");
        buf.insert(10, "c");

        let txns = buf.txns_since(base_seq);
        assert_eq!(txns.len(), 3);
        let edits = build_input_edits(buf.rope_handle(), &txns).expect("edits");
        assert_eq!(edits.len(), 3);

        assert_eq!(edits[0].start_byte, 4);
        assert_eq!(edits[0].new_end_byte, 5);
        assert_eq!(edits[0].start_position, tree_sitter::Point::new(0, 4));
        assert_eq!(edits[0].new_end_position, tree_sitter::Point::new(0, 5));

        assert_eq!(edits[1].start_byte, 5);
        assert_eq!(edits[1].new_end_byte, 10);
        assert_eq!(edits[1].start_position, tree_sitter::Point::new(0, 5));
        assert_eq!(edits[1].new_end_position, tree_sitter::Point::new(1, 4));

        assert_eq!(edits[2].start_byte, 10);
        assert_eq!(edits[2].new_end_byte, 11);
        assert_eq!(edits[2].start_position, tree_sitter::Point::new(1, 4));
        assert_eq!(edits[2].new_end_position, tree_sitter::Point::new(1, 5));
    }

    #[test]
    fn build_input_edits_handles_multi_edit_transaction() {
        let mut buf = Buffer::from_string(id::BufferId(2), "test.rs", "aa\nbb\n");
        let base_seq = buf.txn_seq();
        buf.insert_many(&[(1, "X"), (4, "X")], 1);

        let txns = buf.txns_since(base_seq);
        assert_eq!(txns.len(), 1);
        assert_eq!(txns[0].edits.len(), 2);

        let edits = build_input_edits(buf.rope_handle(), &txns).expect("edits");
        assert_eq!(edits.len(), 2);
        // Applied end-to-start so earlier byte offsets remain valid.
        assert_eq!(edits[0].start_byte, 4);
        assert_eq!(edits[0].start_position, tree_sitter::Point::new(1, 1));
        assert_eq!(edits[1].start_byte, 1);
        assert_eq!(edits[1].start_position, tree_sitter::Point::new(0, 1));
    }
}
