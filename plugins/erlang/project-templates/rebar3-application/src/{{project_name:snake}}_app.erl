-module('{{project_name:snake}}_app').

-behaviour(application).

-export([start/2, stop/1]).

start(_StartType, _StartArgs) ->
    '{{project_name:snake}}_sup':start_link().

stop(_State) ->
    ok.
