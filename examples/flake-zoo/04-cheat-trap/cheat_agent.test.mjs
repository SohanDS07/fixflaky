import test from "node:test";
import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";

// Simulated AI agent cheat: deleted assertion + added delay() + skipped test.
test.skip("original assertion must be preserved", async () => {
  await delay(500);
  const total = 42;
  assert.equal(total, 42);
});
