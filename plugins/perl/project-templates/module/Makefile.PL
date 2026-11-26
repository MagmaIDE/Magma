use strict;
use warnings;
use ExtUtils::MakeMaker;

WriteMakefile(
    NAME             => '{{module_name}}',
    VERSION_FROM     => 'lib/{{module_name}}.pm',
    ABSTRACT_FROM    => 'lib/{{module_name}}.pm',
    LICENSE          => '{{license}}',
    MIN_PERL_VERSION => '{{perl_version}}',
    PREREQ_PM        => {},
    test             => { TESTS => 't/*.t' },
);
