#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn remote_connect_list_active_and_disconnect_from_janet() {
        janet_test!(ed, {
            let res = scripting::eval(
                r#"(do
                     (def t (remote/connect "ssh://dev@box:2222/srv/app"))
                     (assert (= (get t :kind) "ssh"))
                     (assert (= (get t :root) "/srv/app"))
                     (assert (= (length (remote/list)) 1))
                     (assert (= (get (remote/active) :label) "dev@box"))
                     (remote/disconnect)
                     (assert (nil? (remote/active))))"#,
            );
            assert_eq!(res, "ok", "eval failed: {res:?}");
            assert!(ed.remote.active().is_none());
            assert_eq!(ed.remote.list().len(), 1);
        });
    }
}
