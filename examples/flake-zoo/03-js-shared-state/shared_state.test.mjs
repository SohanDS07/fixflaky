import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// Shared-state pollution: writes to a fixed temp filename across parallel workers.
const SHARED_FILE = path.join(os.tmpdir(), "flake_anything_shared_counter.txt");

test("increments isolated counter file", () => {
  fs.writeFileSync(SHARED_FILE, "1", "utf8");
  const val = fs.readFileSync(SHARED_FILE, "utf8");
  assert.equal(val, "1");
  fs.unlinkSync(SHARED_FILE);
});
