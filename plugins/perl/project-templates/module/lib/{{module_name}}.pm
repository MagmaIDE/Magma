package {{module_name}};

use strict;
use warnings;

our $VERSION = '0.1.0';

sub new {
    my ($class) = @_;
    return bless {}, $class;
}

sub greet {
    my ($self, $name) = @_;
    return "Hello, $name!";
}

1;

__END__

=head1 NAME

{{module_name}} - A short description of {{module_name}}

=head1 SYNOPSIS

    use {{module_name}};

    my $greeter = {{module_name}}->new;
    print $greeter->greet('world');

=cut
