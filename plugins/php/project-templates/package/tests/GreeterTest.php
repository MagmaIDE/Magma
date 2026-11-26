<?php

declare(strict_types=1);

namespace {{project_name:pascal}}\Tests;

use PHPUnit\Framework\TestCase;
use {{project_name:pascal}}\Greeter;

final class GreeterTest extends TestCase
{
    public function testGreetsByName(): void
    {
        $greeter = new Greeter();
        $this->assertSame('Hello, world!', $greeter->greet('world'));
    }
}
