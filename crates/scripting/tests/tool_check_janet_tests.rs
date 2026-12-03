//! Tests for per-language toolchain & LSP availability checking,
//! platform-keyed install specs, and on-demand downloading.

#![cfg(feature = "janet")]

#[macro_use]
mod helpers;

#[test]
fn install_resolve_spec_handles_flat_and_platform_keyed_specs() {
    janet_test!(_ed, {
        let flat = scripting::eval_result(
            r#"(let [r (install/resolve-spec {:url "https://x/a.gz" :sha256 "11" :format "gz" :bin "a"})]
                 (string (get r :url) "|" (get r :bin)))"#,
        )
        .unwrap_or_default();
        assert_eq!(flat, r#""https://x/a.gz|a""#);

        let exact = scripting::eval_result(
            r#"(let [r (install/resolve-spec
                          {:bin "srv" :format "tar.gz"
                           :platforms {"macos-aarch64" {:url "https://x/mac.tgz" :sha256 "aa"}
                                       "linux-x86_64"  {:url "https://x/lin.tgz" :sha256 "bb"}}}
                          "macos-aarch64")]
                 (string (get r :url) "|" (get r :bin) "|" (get r :format)))"#,
        )
        .unwrap_or_default();
        assert_eq!(exact, r#""https://x/mac.tgz|srv|tar.gz""#);

        let os_fallback = scripting::eval_result(
            r#"(let [r (install/resolve-spec
                          {:bin "srv" :format "raw"
                           :platforms {"linux" {:url "https://x/lin" :sha256 "cc"}}}
                          "linux-aarch64")]
                 (string (get r :url) "|" (get r :sha256)))"#,
        )
        .unwrap_or_default();
        assert_eq!(os_fallback, r#""https://x/lin|cc""#);

        let missing = scripting::eval_result(
            r#"(describe (install/resolve-spec
                           {:bin "srv" :platforms {"windows-x86_64" {:url "https://x/w.exe" :sha256 "dd"}}}
                           "macos-aarch64"))"#,
        )
        .unwrap_or_default();
        assert_eq!(missing, r#""nil""#);
    });
}

#[test]
fn manifest_toolchain_install_requires_network_capability() {
    janet_test!(_ed, {
        let result = scripting::eval_result(
            r#"(try (plugin/define {:name "zz-tc-net" :version "0.1.0" :languages ["zztcnet"]
                     :toolchain {:id "zztcnet.build" :language "zztcnet" :detect ["zztc.toml"]
                                 :actions {"build" {:program "zztc-bin" :args ["build"]}}
                                 :install {:url "https://x/zztc.gz" :sha256 "00" :format "gz" :bin "zztc-bin"}}
                     :capabilities [:process-execution]})
               ([e] e))"#,
        )
        .unwrap_or_default();
        assert!(
            result.contains("network"),
            "toolchain :install without :network must error: {result}"
        );
    });
}

#[test]
fn resolve_lsp_command_falls_through_when_option_matches_install_bin() {
    janet_test!(_ed, {
        assert_eq!(
            scripting::eval(r#"(option/set "zzopt-lsp-command" "zzopt-missing-srv")"#),
            "ok"
        );
        assert_eq!(
            scripting::eval(r#"(option/set "servers-offer-install" "true")"#),
            "ok"
        );
        assert_eq!(
            scripting::eval(
                r#"(lsp/register-language-spec "zzopt"
                     {:single-file true
                      :install {:url "https://invalid.invalid/zzopt.gz"
                                :sha256 "1234" :format "gz" :bin "zzopt-missing-srv"}})"#
            ),
            "ok"
        );
        scripting::eval(
            r#"(install/resolve-lsp-command "zzopt" (get *lang-lsp-specs* "zzopt"))"#,
        );
        let pending = scripting::eval_result(r#"(string (offer/pending "server" "zzopt"))"#)
            .unwrap_or_default();
        assert_eq!(
            pending, r#""true""#,
            "default <lang>-lsp-command matching :install :bin must fall through to download offer"
        );
    });
}

#[test]
fn check_lsp_reports_none_missing_and_installed_states() {
    janet_test!(_ed, {
        let none = scripting::eval_result(r#"(string (get (tools/check-lsp "zznone") :status))"#)
            .unwrap_or_default();
        assert_eq!(none, r#""none""#);

        assert_eq!(
            scripting::eval(
                r#"(lsp/register-language-spec "zzsys"
                     {:single-file true :install {:url "https://x/sh" :sha256 "00" :format "raw" :bin "sh"}})"#
            ),
            "ok"
        );
        let sys = scripting::eval_result(
            r#"(let [r (tools/check-lsp "zzsys")]
                 (string (get r :status) "|" (get r :source) "|" (truthy? (get r :path))))"#,
        )
        .unwrap_or_default();
        assert_eq!(sys, r#""installed|system|true""#);

        assert_eq!(
            scripting::eval(
                r#"(lsp/register-language-spec "zzmiss"
                     {:single-file true :install {:url "https://x/m.gz" :sha256 "ab" :format "gz" :bin "zz-nonexistent-lsp-xyz"}})"#
            ),
            "ok"
        );
        let miss = scripting::eval_result(
            r#"(let [r (tools/check-lsp "zzmiss")]
                 (string (get r :status) "|" (get r :installable) "|" (get r :name)))"#,
        )
        .unwrap_or_default();
        assert_eq!(miss, r#""missing|true|zz-nonexistent-lsp-xyz""#);
    });
}

#[test]
fn check_toolchains_reports_installed_and_missing_toolchains() {
    janet_test!(_ed, {
        assert_eq!(
            scripting::eval(
                r#"(toolchain/register {:id "zzchk.sys" :language "zzchk" :detect ["zz.toml"]
                     :actions {"build" {:program "sh" :args ["-c" "true"]}}})"#
            ),
            "ok"
        );
        assert_eq!(
            scripting::eval(
                r#"(toolchain/register {:id "zzchk.miss" :language "zzchk" :detect ["zz2.toml"]
                     :actions {"build" {:program "zz-nonexistent-tc-xyz" :args ["build"]}}
                     :install {:url "https://x/tc.tar.gz" :sha256 "cd" :format "tar.gz" :bin "zz-nonexistent-tc-xyz"}})"#
            ),
            "ok"
        );
        let summary = scripting::eval_result(
            r#"(let [tcs (tools/check-toolchains "zzchk")
                     by-id (fn [id] (find |(= (get $ :id) id) tcs))
                     a (by-id "zzchk.sys")
                     b (by-id "zzchk.miss")]
                 (string (get a :status) ":" (get a :source) "|"
                         (get b :status) ":" (get b :installable)))"#,
        )
        .unwrap_or_default();
        assert_eq!(summary, r#""installed:system|missing:true""#);
    });
}

#[test]
fn ensure_language_downloads_missing_lsp_and_toolchain() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor();
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    ed.background = Some(kernel::runtime::BackgroundHandle::new(runtime, tx));

    assert_eq!(
        scripting::eval(
            r#"(lsp/register-language-spec "zzdl"
                 {:single-file true
                  :install {:url "https://invalid.invalid/zzdl-lsp.gz"
                            :sha256 "aaaa" :format "gz" :bin "zzdl-missing-lsp"}})"#
        ),
        "ok"
    );
    assert_eq!(
        scripting::eval(
            r#"(toolchain/register {:id "zzdl.tc" :language "zzdl" :detect ["zzdl.toml"]
                 :actions {"build" {:program "zzdl-missing-tc" :args ["build"]}}
                 :install {:url "https://invalid.invalid/zzdl-tc.tar.gz"
                           :sha256 "bbbb" :format "tar.gz" :bin "zzdl-missing-tc"}})"#
        ),
        "ok"
    );
    assert_eq!(
        scripting::eval(
            r#"(toolchain/register {:id "zzdl.unpinned" :language "zzdl" :detect ["zzdl2.toml"]
                 :actions {"build" {:program "zzdl-unpinned-bin" :args ["build"]}}})"#
        ),
        "ok"
    );

    let res = scripting::eval_result(
        r#"(let [r (tools/ensure-language "zzdl")]
             (string (length (get r :started)) "|"
                     (length (get r :unavailable)) "|"
                     (install/in-flight? "servers/zzdl") "|"
                     (install/in-flight? "toolchains/zzdl.tc")))"#,
    )
    .unwrap_or_default();
    assert_eq!(res, r#""2|1|true|true""#);
}

#[test]
fn ensure_language_offer_mode_posts_offers_without_fetching() {
    janet_test!(_ed, {
        assert_eq!(
            scripting::eval(r#"(option/set "servers-offer-install" "true")"#),
            "ok"
        );
        assert_eq!(
            scripting::eval(
                r#"(lsp/register-language-spec "zzoff"
                     {:single-file true
                      :install {:url "https://invalid.invalid/zzoff-lsp.gz"
                                :sha256 "cccc" :format "gz" :bin "zzoff-missing-lsp"}})"#
            ),
            "ok"
        );
        assert_eq!(
            scripting::eval(
                r#"(toolchain/register {:id "zzoff.tc" :language "zzoff" :detect ["zzoff.toml"]
                     :actions {"build" {:program "zzoff-missing-tc" :args ["build"]}}
                     :install {:url "https://invalid.invalid/zzoff-tc.tar.gz"
                               :sha256 "dddd" :format "tar.gz" :bin "zzoff-missing-tc"}})"#
            ),
            "ok"
        );

        let res = scripting::eval_result(
            r#"(let [r (tools/ensure-language "zzoff" :offer)]
                 (string (length (get r :offered)) "|"
                         (offer/pending "server" "zzoff") "|"
                         (offer/pending "toolchain" "zzoff.tc") "|"
                         (install/in-flight? "servers/zzoff") "|"
                         (install/in-flight? "toolchains/zzoff.tc")))"#,
        )
        .unwrap_or_default();
        assert_eq!(res, r#""2|true|true|false|false""#);
    });
}

#[test]
fn check_and_install_language_tools_commands_work() {
    let _lock = helpers::acquire_janet_lock();
    let mut ed = helpers::make_editor();
    scripting::init(&mut ed);
    let _editor_scope = scripting::EditorScope::new(&mut ed);
    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    ed.background = Some(kernel::runtime::BackgroundHandle::new(runtime, tx));

    assert_eq!(
        scripting::eval(
            r#"(lsp/register-language-spec "zzcmd"
                 {:single-file true
                  :install {:url "https://invalid.invalid/zzcmd.gz"
                            :sha256 "eeee" :format "gz" :bin "zzcmd-missing-lsp"}})"#
        ),
        "ok"
    );
    assert_eq!(
        scripting::eval(r#"(editor/run-command "check-language-tools" "zzcmd")"#),
        "ok"
    );
    assert_eq!(
        scripting::eval(r#"(editor/run-command "install-language-tools" "zzcmd")"#),
        "ok"
    );
    let in_flight = scripting::eval_result(r#"(string (install/in-flight? "servers/zzcmd"))"#)
        .unwrap_or_default();
    assert_eq!(
        in_flight, r#""true""#,
        "install-language-tools command must start downloading the missing LSP"
    );
}
