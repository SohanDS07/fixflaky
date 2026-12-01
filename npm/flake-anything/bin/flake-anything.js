#!/usr/bin/env node
"use strict";

const { spawnSync } = require("child_process");
const fs = require("fs");
const https = require("https");
const path = require("path");

const pkg = require("../package.json");
const VERSION = pkg.version;
const REPO = "REPLACE_WITH_GITHUB_USER/flake-anything";

function getTarget() {
  const key = `${process.platform}-${process.arch}`;
  const map = {
    "win32-x64": { target: "x86_64-pc-windows-msvc", bin: "flake-anything.exe" },
    "linux-x64": { target: "x86_64-unknown-linux-gnu", bin: "flake-anything" },
    "darwin-x64": { target: "x86_64-apple-darwin", bin: "flake-anything" },
    "darwin-arm64": { target: "aarch64-apple-darwin", bin: "flake-anything" },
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
      .get(url, { headers: { "User-Agent": "flake-anything-npm" } }, (res) => {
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
    const url = `https://github.com/${REPO}/releases/download/v${VERSION}/flake-anything-${target}${process.platform === "win32" ? ".exe" : ""}`;
    try {
      await download(url, binPath);
      if (process.platform !== "win32") {
        fs.chmodSync(binPath, 0o755);
      }
    } catch (err) {
      console.error(`Failed to download binary from ${url}: ${err.message}`);
      console.error("Fallback: install via `cargo install flake-anything`");
      process.exit(1);
    }
  }

  const res = spawnSync(binPath, process.argv.slice(2), { stdio: "inherit" });
  process.exit(res.status ?? 1);
}

main();
