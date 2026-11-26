import test from 'node:test';
import assert from 'node:assert/strict';
import { greet } from '../{{source_dir}}/greet.js';

test('greets by name', () => {
  assert.equal(greet('world'), 'Hello, world!');
});
