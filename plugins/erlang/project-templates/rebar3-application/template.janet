(template/define
  {:id "erlang.rebar3"
   :name "Erlang Application (rebar3)"
   :description "A supervised OTP application built with rebar3: app/supervisor modules, EUnit suite, and rebar3 compile/eunit/shell wired up. Application and module names derive from the snake_case project name."
   :category "application"
   :language "erlang"
   :source "."
   :toolchain "erlang.rebar3"
   :variables {:otp_version {:type "choice"
                             :default "27"
                             :choices ["26" "27" "28"]
                             :description "Minimum OTP major version"}}})
