<?php

declare(strict_types=1);

namespace {{namespace}}\Tests;

use PHPUnit\Framework\TestCase;
use {{namespace}}\Greeter;

final class GreeterTest extends TestCase
{
    public function testGreetsByName(): void
    {
        $greeter = new Greeter();
        $this->assertSame('Hello, world!', $greeter->greet('world'));
    }
}
