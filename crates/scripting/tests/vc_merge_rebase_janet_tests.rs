#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn vc_merge_conflicts_resolve_and_rebase_parse_from_janet() {
        janet_test!(ed, {
            let src = "a\n<<<<<<< HEAD\nours\n||||||| base\nbase\n=======\ntheirs\n>>>>>>> feat\nb\n";
            let buf_id = ed.create_buffer_from_str("conflict.txt", src);
            let res = scripting::eval(&format!(
                r#"(do
                     (def hunks (vc/merge-conflicts {buf_id}))
                     (assert (= (length hunks) 1))
                     (assert (= (get (first hunks) :base) "base"))
                     (def rem (vc/merge-resolve {buf_id} 0 "theirs"))
                     (assert (= rem 0))
                     (def plan (vc/rebase-parse "pick 1111111 init\nsquash 2222222 fix\n"))
                     (assert (= (length plan) 2))
                     (assert (= (get (in plan 1) :action) "squash")))"#
            ));
            assert_eq!(res, "ok", "eval failed: {res:?}");
            let resolved = {
                let arc = ed.buffers.get(buf_id).unwrap();
                let b = arc.lock().unwrap();
                b.slice(0, b.len())
            };
            assert_eq!(resolved, "a\ntheirs\nb\n");
        });
    }
}
