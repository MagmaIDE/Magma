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
}
