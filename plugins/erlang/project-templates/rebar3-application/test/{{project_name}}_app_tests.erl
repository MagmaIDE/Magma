-module('{{project_name}}_app_tests').

-include_lib("eunit/include/eunit.hrl").

app_module_loaded_test() ->
    {module, '{{project_name}}_app'} = code:ensure_loaded('{{project_name}}_app').

sup_module_loaded_test() ->
    {module, '{{project_name}}_sup'} = code:ensure_loaded('{{project_name}}_sup').
