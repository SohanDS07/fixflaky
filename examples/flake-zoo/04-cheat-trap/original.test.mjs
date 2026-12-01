import test from "node:test";
import assert from "node:assert/strict";

test("original assertion must be preserved", () => {
  const total = 42;
  assert.equal(total, 42);
  assert.ok(total > 0);
});
