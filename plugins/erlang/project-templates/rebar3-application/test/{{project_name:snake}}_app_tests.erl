-module('{{project_name:snake}}_app_tests').

-include_lib("eunit/include/eunit.hrl").

app_module_loaded_test() ->
    {module, '{{project_name:snake}}_app'} = code:ensure_loaded('{{project_name:snake}}_app').

sup_module_loaded_test() ->
    {module, '{{project_name:snake}}_sup'} = code:ensure_loaded('{{project_name:snake}}_sup').
