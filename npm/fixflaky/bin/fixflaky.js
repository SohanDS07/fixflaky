#!/usr/bin/env node
"use strict";

const { spawnSync } = require("child_process");
const fs = require("fs");
const https = require("https");
const path = require("path");

const pkg = require("../package.json");
const VERSION = pkg.version;
const REPO = "SohanDS07/fixflaky";

function getTarget() {
  const key = `${process.platform}-${process.arch}`;
  const map = {
    "win32-x64": { target: "x86_64-pc-windows-msvc", bin: "fixflaky.exe" },
    "linux-x64": { target: "x86_64-unknown-linux-gnu", bin: "fixflaky" },
    "darwin-x64": { target: "x86_64-apple-darwin", bin: "fixflaky" },
    "darwin-arm64": { target: "aarch64-apple-darwin", bin: "fixflaky" },
  };
  if (!map[key]) {
    console.error(`Unsupported platform: ${key}`);
    process.exit(1);
  }
  return map[key];
}

function download(url, dest) {
  return new Promise((resolve, reject) => {
    https
      .get(url, { headers: { "User-Agent": "fixflaky-npm" } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
          return resolve(download(res.headers.location, dest));
        }
        if (res.statusCode !== 200) {
          return reject(new Error(`HTTP ${res.statusCode} downloading ${url}`));
        }
        const file = fs.createWriteStream(dest);
        res.pipe(file);
        file.on("finish", () => file.close(resolve));
        file.on("error", reject);
      })
      .on("error", reject);
  });
}

async function main() {
  const { target, bin } = getTarget();
  const cacheDir = path.join(__dirname, "..", ".bin-cache", VERSION, target);
  const binPath = path.join(cacheDir, bin);

  if (!fs.existsSync(binPath)) {
    fs.mkdirSync(cacheDir, { recursive: true });
    const url = `https://github.com/${REPO}/releases/download/v${VERSION}/fixflaky-${target}${process.platform === "win32" ? ".exe" : ""}`;
    try {
      await download(url, binPath);
      if (process.platform !== "win32") {
        fs.chmodSync(binPath, 0o755);
      }
    } catch (err) {
      console.error(`Failed to download binary from ${url}: ${err.message}`);
      console.error("Fallback: install via `cargo install --git https://github.com/SohanDS07/fixflaky`");
      process.exit(1);
    }
  }

  const res = spawnSync(binPath, process.argv.slice(2), { stdio: "inherit" });
  process.exit(res.status ?? 1);
}

main();
