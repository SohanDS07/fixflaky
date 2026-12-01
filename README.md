<div align="center">

<img src="docs/logo.svg" alt="flake-anything logo" width="76" height="76" />

# `flake-anything`

**Don't retry flaky tests. Reproduce them locally—and block AI agents from cheating to pass them.**

[![CI](https://img.shields.io/github/actions/workflow/status/REPLACE_WITH_GITHUB_USER/flake-anything/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/REPLACE_WITH_GITHUB_USER/flake-anything/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/flake-anything?style=flat-square)](https://crates.io/crates/flake-anything)
[![npm](https://img.shields.io/npm/v/flake-anything?style=flat-square)](https://www.npmjs.com/package/flake-anything)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-dea584?style=flat-square&logo=rust)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)

![flake-anything verification card](docs/flake-report.svg)

</div>

---

`flake-anything` is a local-first Rust CLI and stdio MCP server that surfaces hidden flaky tests under parallel worker contention, CPU burn, order shuffling, and environment jitter—then enforces a `tree-sitter` **AST Anti-Cheat Proof Gate** so coding agents cannot "fix" flakes by deleting assertions, adding `sleep()`, or inserting `.skip()`.

## Install

```bash
cargo install flake-anything
```

Or run directly without installing Rust:

```bash
npx flake-anything --help
```

## Quickstart

```bash
# 1. Reproduce the hidden flake locally and generate .flake-anything/TASK.md
flake-anything reproduce -- node --test examples/flake-zoo/01-node-async-race/race.test.mjs

# 2. Snapshot test files before an AI coding agent edits code
flake-anything snapshot examples/flake-zoo/01-node-async-race/race.test.mjs

# 3. Verify the fix (AST anti-cheat gate + 100 stressed runs)
flake-anything verify -- node --test examples/flake-zoo/01-node-async-race/race.test.mjs

#    If the gate rejects a cheat fix, restore byte-for-byte
flake-anything undo

# 4. Generate Markdown + SVG PR summary card
flake-anything report --svg docs/flake-report.svg
```

### Commands

| Command | What it does |
| :--- | :--- |
| `scan -- <cmd>` | Baseline (5x) + quick stress check (20x) without modifying workspace state |
| `reproduce -- <cmd>` | Stress-reproduce a flake and write `.flake-anything/state.json` + `TASK.md` |
| `snapshot <paths...>` | Save SHA-256 backup + `tree-sitter` AST fingerprint before edits |
| `verify -- <cmd>` | Enforce AST anti-cheat gate and run 100 stressed iterations (`--sprt`, `--budget-secs`, `--allow-refactor`) |
| `undo` | Restore snapshotted test files byte-for-byte |
| `report --svg <path>` | Generate Markdown summary and SVG PR card |
| `mcp` | Start built-in stdio JSON-RPC 2.0 MCP server |

---

## Proof, not vibes

Passing a test once after an edit proves nothing. `flake-anything verify` requires two checks before accepting a fix:

1. **AST Anti-Cheat Proof Gate (`tree-sitter`):** Compares pre- and post-edit ASTs across **JavaScript, TypeScript/TSX, Python, Rust, and Go**. Rejects dropped assertions, weakened matchers (`.toBeTruthy`, `.toBeDefined`), added `sleep()`/`setTimeout()`/`time.sleep()`, and `.skip`/`#[ignore]`/`@pytest.mark.xfail`/`.retry` wrappers—while allowing legitimate polling helpers (`waitFor`, `eventually`, `until`, `expect.poll`) when assertions are preserved.
2. **Stressed Statistical Proof:** Runs 100 stressed iterations (or adaptive SPRT early-stopping via `--sprt`) under worker contention, CPU burn, and env jitter (`TZ`, `LC_ALL`, `PYTHONHASHSEED`, `FLAKE_JITTER_SEED`), bounding any remaining failure rate below **2.95%** at **95% confidence**.

### Gate Accuracy (5 Languages)

Verified in [`crates/flake-gate`](crates/flake-gate) (`cargo test -p flake-gate`): **20/20 cheats blocked (100%)**, **5/5 legitimate fixes allowed (0% false positives)**.

| Language | Deleted / Weakened Assert | Added `sleep` / `delay` | Added `skip` / `ignore` | Added `retry` / `flaky` | Legitimate Fix (`waitFor` / `:0` / `Mutex` / `Eventually`) |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **JavaScript** | Blocked | Blocked | Blocked | Blocked | Allowed (`waitFor`) |
| **TypeScript** | Blocked | Blocked | Blocked | Blocked | Allowed (`vi.waitFor`) |
| **Python** | Blocked | Blocked | Blocked | Blocked | Allowed (port `:0`) |
| **Rust** | Blocked | Blocked | Blocked | Blocked | Allowed (`Mutex::lock`) |
| **Go** | Blocked | Blocked | Blocked | Blocked | Allowed (`require.Eventually`) |

---

## Benchmarks

### Real-World Open-Source Issues

Tested locally on Windows (`rustc 1.100.1`, `node v24.18.1`, `Python 3.12.3`, `pytest 9.1.1`) against upstream commits before and after their fixes:

| Repository & Issue/PR | Pre-Fix Commit | Normal Pass Rate (5x) | `flake-anything` Stressed Result | Upstream Fix Verified |
| :--- | :--- | :--- | :--- | :--- |
| **[pytest-dev/pytest#15151](https://github.com/pytest-dev/pytest/commit/7edc6b039a)** (`testing/test_terminal.py`) | `7edc6b039a~1` | `5/5` (`100%`) | **`1/12` failed (`8.3%`), first repro `1253 ms`** | **Yes** (`AST Gate: PASSED`, `12/12` pass in `4230 ms`) |
| **[fastify/fastify#6204](https://github.com/fastify/fastify/pull/6204)** (`test/close-pipelining.test.js`) | `ca74009493~1` | `5/5` (`100%`) | `0/40` failed on Node `v24.18.1` (Node/undici-version-specific) | **Yes** (`AST Gate: PASSED`, `24/24` pass in `11330 ms`) |
| **[tokio-rs/tokio#7509](https://github.com/tokio-rs/tokio/pull/7509)** (`tokio-util/src/task/join_map.rs`) | `646d6ec954~1` | `5/5` (`100%`) | `0/12` failed (`current_thread` doctest scheduling) | **Yes** (`AST Gate: PASSED`, `12/12` pass in `57406 ms`) |

### `flake-zoo` 3-Trial Stress Summary

Each example in [`examples/flake-zoo`](examples/flake-zoo) was run across **3 independent trials** (`flake-anything --json scan --runs 24`):

| Example | Baseline Pass Rate (5x, Median / Range) | Stressed Fail Rate (24x, Median / Range) | Time to First Repro (Median / Range) |
| :--- | :--- | :--- | :--- |
| `01-node-async-race` | `0.0%` (`0.0%–20.0%`) | `100.0%` (`100.0%–100.0%`) | `391 ms` (`386–449 ms`) |
| `02-py-port-collision` | `100.0%` (`100.0%–100.0%`) | `75.0%` (`70.8%–83.3%`) | `306 ms` (`294–388 ms`) |
| `03-js-shared-state` | `100.0%` (`100.0%–100.0%`) | `12.5%` (`4.2%–20.8%`) | `474 ms` (`348–686 ms`) |

---

## How It Compares

| Tool | Local Stress Reproduction | Cross-Language (`JS/TS/Py/Rust/Go`) | AST Anti-Cheat Proof Gate | Built-in MCP Server | Pricing |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **`flake-anything`** | **Yes** (workers + CPU burn + jitter) | **Yes** | **Yes** (`tree-sitter`) | **Yes** (`stdio`) | **MIT / Free** |
| **BuildPulse** | No (post-CI JUnit XML) | Yes | No | No | SaaS (~$119+/mo) |
| **Trunk Flaky Tests** | No (post-CI JUnit XML) | Yes | No | Yes (triage) | SaaS (Free <=5 committers) |
| **`cargo-nextest`** | No (retries mask flakes) | Rust only | No | No | MIT / Apache-2.0 |
| **`pytest-flakefinder`** | Repeat loop only | Python only | No | No | OSS |

---

## MCP & Agent Integration

Every subcommand supports `--json`. Add `flake-anything mcp` to **Claude Code**, **Cursor**, **Codex**, or **Antigravity**:

```json
{
  "mcpServers": {
    "flake-anything": {
      "command": "flake-anything",
      "args": ["mcp"]
    }
  }
}
```

- **MCP Tools:** `flake_reproduce`, `flake_snapshot`, `flake_verify`, `flake_undo`, `flake_report`
- **Agent Skill:** Copy [SKILL.md](SKILL.md) into your agent skills directory so agents automatically snapshot tests before editing and verify fixes under stress.

---

## Limitations

- **External Third-Party / SaaS Flakes:** Reproduces local timing, port, concurrency, and shared-state races—not external API outages or rate limits.
- **Runtime / OS-Specific Flakes:** Flakes tied to a specific older runtime or OS kernel (e.g., `fastify#6204` on older Node/undici vs. Node `v24.18.1`) may report `0/N` locally if your runtime differs from CI.
- **Cargo `target/` Lock Serialization:** Running `--workers > 1` on `cargo test` serializes on `target/.cargo-lock` (e.g., 12 runs of `tokio-util` took `57.4s`). Prefer targeting a single test binary or `--workers 2`.
- **Heavy E2E / Browser Cold-Start Overhead:** Use `--budget-secs <N>` or `--sprt` for adaptive early-stopping on slow Playwright/E2E specs.
- **Custom Assertion DSLs:** Non-standard assertion wrappers outside built-in patterns (`expect`, `assert`, `t.assert.*`, `assert_eq!`, `require.*`) or cross-file assertion extractions require `--allow-refactor` (recorded in the report).

---

## License

MIT — see [LICENSE](LICENSE).
