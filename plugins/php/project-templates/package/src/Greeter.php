<?php

declare(strict_types=1);

namespace {{project_name:pascal}};

final class Greeter
{
    public function greet(string $name): string
    {
        return "Hello, {$name}!";
    }
}
