import test from "node:test";
import assert from "node:assert/strict";
import { pbkdf2 } from "node:crypto";
import { promisify } from "node:util";
import { setTimeout as delay } from "node:timers/promises";

const pbkdf2Async = promisify(pbkdf2);

test("async worker completes crypto initialization within SLA window", async () => {
  let initialized = false;
  let keyLen = 0;

  const startWorker = async () => {
    const derived = await pbkdf2Async("secret", "salt", 120_000, 32, "sha256");
    keyLen = derived.length;
    initialized = true;
  };

  const workerPromise = startWorker();
  await delay(18);
  assert.equal(initialized, true, "worker failed to initialize before 18ms deadline");
  assert.equal(keyLen, 32, "derived key length must be 32");
  await workerPromise;
});
