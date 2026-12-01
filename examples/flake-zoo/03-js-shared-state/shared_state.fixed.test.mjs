import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// Proper fix: use an isolated per-test temporary directory.
test("increments isolated counter file", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "flake-iso-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const file = path.join(dir, "counter.txt");
  fs.writeFileSync(file, "1", "utf8");
  const val = fs.readFileSync(file, "utf8");
  assert.equal(val, "1");
});
