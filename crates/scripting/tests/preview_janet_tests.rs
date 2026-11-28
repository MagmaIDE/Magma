#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn preview_api_opens_sessions_parses_csv_and_detects_urls() {
        janet_test!(ed, {
            scripting::eval(
                r###"(do
                     (preview/register {:id "custom.pdf" :kind "design" :extensions ["pdf"] :title "PDF"})
                     (def v (preview/viewer-for-path "spec.pdf"))
                     (assert (= (get v :id) "custom.pdf"))
                     (def url (preview/detect-url "Ready at http://localhost:4321/"))
                     (assert (= url "http://localhost:4321"))
                     (def id (preview/open {:kind "web" :title "Astro" :url url}))
                     (assert (preview/set-viewport id "tablet"))
                     (def tbl (preview/parse-csv "a,b\n1,2\n"))
                     (assert (= (length (get tbl :rows)) 1))
                     (def html (preview/render-markdown "## Hi\n"))
                     (assert (string/find "<h2>Hi</h2>" html)))"###,
            );

            assert_eq!(ed.previews.sessions().len(), 1);
            assert_eq!(ed.previews.sessions()[0].viewport, "tablet");
            assert_eq!(
                ed.previews.last_dev_server_url.as_deref(),
                Some("http://localhost:4321")
            );
        });
    }

    #[test]
    fn preview_open_with_buffer_id_ties_session_to_buffer() {
        janet_test!(ed, {
            let buf_a = ed.create_buffer("doc.md");
            let buf_b = ed.create_buffer("other.md");

            scripting::eval(&format!(
                r###"(do
                     (def id (preview/open {{:kind "markdown" :buffer-id {buf_a} :title "Doc" :path "doc.md" :content "# Doc\n"}}))
                     (def items (preview/list))
                     (assert (= (length items) 1))
                     (assert (= (get (first items) :id) id))
                     (assert (= (get (first items) :buffer-id) {buf_a}))
                     (assert (= (get (first items) :mode) "split")))"###
            ));

            assert_eq!(
                ed.previews.mode_for_buffer(buf_a),
                kernel::state::preview::PreviewMode::Split
            );
            assert_eq!(
                ed.previews.mode_for_buffer(buf_b),
                kernel::state::preview::PreviewMode::Editor
            );
            assert!(ed.previews.session_for_buffer(buf_b).is_none());
        });
    }
}
