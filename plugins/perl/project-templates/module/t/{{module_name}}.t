use strict;
use warnings;

use Test::More;

BEGIN {
    use_ok('{{module_name}}') or BAIL_OUT('cannot load {{module_name}}');
}

can_ok('{{module_name}}', 'new');
can_ok('{{module_name}}', 'greet');

my $greeter = {{module_name}}->new;
is($greeter->greet('world'), 'Hello, world!', 'greets by name');

done_testing();
