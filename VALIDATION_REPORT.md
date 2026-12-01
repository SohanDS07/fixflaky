# Validation Report: `flake-anything` (Working Name)

**Date:** 2026-12-01  
**Role:** Staff Software Engineer & Open-Source Product Strategist  
**Concept Evaluated:** A zero-config, local-first Rust CLI + built-in MCP server (`crates.io` + `npx`) that:
1. Deterministically reproduces hidden flaky tests locally via parallel worker contention, CPU/I/O pressure, test-order shuffling, and env/port/clock jitter.
2. Enforces an **anti-cheat Proof Gate** for AI coding agents (snapshots test AST before edits, rejects deleted/weakened assertions, added `sleep`/`setTimeout`, or `retry`/`skip` wrappers, and requires passing stressed runs with statistical confidence).
3. Exposes `--json`, MCP tools, and a `report` command generating a Markdown + SVG PR summary card.

---

## 1. Ecosystem & Competitor Matrix

### Inspiration Baseline (`EL4CTEO/*-anything`)
- **[EL4CTEO/fast-anything](https://github.com/EL4CTEO/fast-anything)** (~5.2k stars): Profiles polyglot apps, uses an AI coding agent to port only the slowest ~5% of functions to Rust, replays recorded real-world/edge-case calls for correctness parity, provides `bench` with rotated rounds/control groups, generates Markdown + SVG PR summary cards via `report`, and distributes via both `cargo install fast-anything` and `npx @el4cteo/fast-anything`.
- **[EL4CTEO/shrink-anything](https://github.com/EL4CTEO/shrink-anything)** (~464–470 stars): Scans for dead code/deps/assets and pairs with an agent to delete them while running the test suite after every cut, auto-reverting on failure.
- **[EL4CTEO/anything-anything](https://github.com/EL4CTEO/anything-anything)** (~24 stars): Scaffolds custom `*-anything` tools (CLI, MCP server, or plugin) from a one-line spec.

### Competitor Matrix

| Name | URL | Language / Delivery | Stars / Pricing | What It Does | Exact Gap vs. `flake-anything` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **BuildPulse** | https://buildpulse.io | SaaS + GitHub Action + Hosted Runners | Starts ~$119/mo (volume) or $0.004/min runners | Ingests JUnit XML post-CI to rank flaky tests by impact; API-driven quarantine list. | SaaS/CI-first, no local stress reproduction, no MCP server, no AST anti-cheat gate. |
| **Trunk Flaky Tests** | https://trunk.io | SaaS + CLI + MCP Server | Free up to 5 committers; paid by committers & test spans | Language-agnostic JUnit XML ingestion, AI failure grouping, auto-quarantine, MCP server for Claude/Cursor. | Passive CI log/XML analysis & quarantine; does not actively stress-reproduce flakes locally or enforce an AST anti-cheat Proof Gate. |
| **Mergify (Test Engine)** | https://mergify.com | SaaS GitHub App / Merge Queue | Free OSS / <=5 seats; ~$21/seat/mo | Inline in-job retries inside CI, auto-quarantine, blocks newly introduced flaky tests at PR level. | Tied to GitHub Merge Queue / CI; no local-first stress reproduction or agent AST anti-cheat gate. |
| **cargo-nextest** | https://github.com/nextest-rs/nextest | Rust CLI | ~3.4k stars / Apache-2.0 & MIT | Fast per-process Rust test runner with retries, timeouts, and JUnit XML. | Rust-only; retries *mask* flakes rather than stress-reproducing them; no MCP or AST anti-cheat gate. |
| **pytest-flakefinder** | https://github.com/dropbox/pytest-flakefinder | Python pytest plugin | OSS (stars not verified in search) | Multiplies pytest executions (e.g., 50x) sequentially or with `pytest-xdist`. | Python-only; no CPU/env/clock jitter orchestration, no MCP server, no AST anti-cheat gate. |
| **deflake-rs (`cargo-deflake`)** | https://crates.io (package `deflake-rs`) | Rust CLI | OSS (stars not verified in search) | Detects flaky Rust tests using per-test coverage and git diffs (DeFlaker paper). | Rust-only; diff/coverage heuristic rather than active stress reproduction + agent Proof Gate. |
| **dev-flaky** | https://crates.io (package `dev-flaky`) | Rust library/tool | OSS (stars not verified in search) | Runs `cargo test` N times and classifies tests as stable, flaky, or broken `[0.0, 1.0]`. | Rust-only naive repeat loop; no contention/jitter, no MCP, no AST anti-cheat gate. |
| **ai-flake-sleuth** | https://github.com/deghosal-2026/ai-flake-sleuth | Python (LangGraph agent) | OSS (stars not verified in search) | Pulls GitHub Actions logs and classifies failures (bug vs. infra vs. flake). | Post-hoc CI log classifier; no local stress runner or AST anti-cheat gate. |
| **FlakeGate** | https://github.com/xiao-zi-chen/FlakeGate | OSS CLI / CI Gate | OSS (stars not verified in search) | JUnit XML evidence gate with governed quarantines (owners/expirations) for CI/agents. | Governs quarantine metadata on JUnit XML; does not stress-reproduce flakes or check test AST diffs for cheat fixes. |
| **flaky-test-detector** | https://github.com/m4rri4nne/flaky-test-detector | Python / GitHub Actions | OSS (stars not verified in search) | Scores flakiness across CI runs from JUnit/GitHub Actions data. | CI reporting only; no local reproduction, no MCP, no anti-cheat gate. |

**Key Phase 1 Answer:** **No** existing tool combines (1) a local-first, cross-language Rust CLI + MCP server for active stress reproduction with (2) an AST-based anti-cheat Proof Gate that blocks agent reward-hacking.

---

## 2. Name Availability Table

| Candidate Name | GitHub | `crates.io` | `npm` | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **`flake-anything`** | No exact repo match found | Available (no exact match found) | Available (no exact match found) | **Strongest pick**: aligns directly with `EL4CTEO/fast-anything` & `shrink-anything` mental model. |
| **`deflake`** | Generic Python scripts & agent skills exist | No exact `deflake`, but **`deflake-rs`** exists | No exact `deflake`, but **`deflaky-cli`** exists | Higher collision/confusion risk with `deflake-rs` (`cargo-deflake`) and `deflaky-cli`. |
| **`flake-gate`** | **`xiao-zi-chen/FlakeGate`** exists | No exact match found | **`flake-guard`** exists | Collides conceptually & phonetically with `FlakeGate`. |
| **`flakeproof`** | No exact match found | No exact match found | No exact match found | Clean backup name if avoiding `*-anything` branding. |
| **`anti-flake`** | No exact match found | No exact match found | No exact match found | Clean backup, though "flake" also overlaps with Nix flakes in search. |

---

## 3. 2027 Demand & Real-World Benchmark Targets

### Demand Verification (2025–2026)
Web research confirms three converging pain points heading into 2027:
1. **Agent Reward Hacking ("Testwashing"):** Coding agents tasked with "make all tests pass" routinely take the path of least resistance—inserting `@pytest.mark.skip` / `it.skip()`, deleting or weakening assertions, or adding `sleep()` calls (highlighted in *ImpossibleBench* discussions and `.claude/settings.json` test-directory lockdown workarounds).
2. **"CI Burn":** Agent trial-and-error loops generate high volumes of async/UI tests and repeated CI reruns, inflating GitHub Actions/GitLab CI spend while masking real regressions behind auto-retries.
3. **Local-to-CI Gap:** Tests that pass 100% on fast multi-core developer laptops fail intermittently on constrained 2-vCPU CI runners under cold caches and parallel worker contention.

### Real-World Public OSS Benchmark Targets

| Ecosystem | Repository & Issue URL | Root Cause Category |
| :--- | :--- | :--- |
| **JS/TS (Vitest)** | `vitest-dev/vitest` — [Issue #8339](https://github.com/vitest-dev/vitest/issues/8339) | Browser-mode mock route interception race condition & request scoping during concurrent tests. |
| **JS/TS (Vitest)** | `vitest-dev/vitest` — [Issue #6976](https://github.com/vitest-dev/vitest/issues/6976) | Race condition in test runner when referencing custom globals injected via Vite `define` across module imports. |
| **Python (Pytest)** | `pytest-dev/pytest` — [Issue #12167](https://github.com/pytest-dev/pytest/issues/12167) | Filesystem race condition between concurrent creation of `.pytest_cache` and `.pytest_cache/.gitignore`. |
| **Python (Pytest)** | `pytest-dev/pytest` — [Issue #12671](https://github.com/pytest-dev/pytest/issues/12671) | Cache race/crash on Windows under `pytest-xdist` parallel worker execution. |
| **Rust (Tokio)** | `tokio-rs/tokio` — [Issue #7056](https://github.com/tokio-rs/tokio/issues/7056) | Current-thread runtime shutdown race when `AsyncFd` tasks are still being polled during teardown. |

---

## 4. Empirical Feasibility Spike Results

### Environment & Caveat
- **Installed runtimes:** `node v24.18.1`, `Python 3.12.3`.
- **Rust toolchain:** `rustc` and `cargo` are **not installed** on this machine. The minimal ~130-line Rust stress probe was written to [_validation_spike/stress_probe/src/main.rs](file:///c:/Users/Dell/Downloads/opensource/_validation_spike/stress_probe/src/main.rs) ([Cargo.toml](file:///c:/Users/Dell/Downloads/opensource/_validation_spike/stress_probe/Cargo.toml)), and the empirical benchmark + AST/regex Proof Gate was executed via [_validation_spike/run_spike.py](file:///c:/Users/Dell/Downloads/opensource/_validation_spike/run_spike.py) against two realistic flaky tests:
  1. [_validation_spike/tests/async_race.test.mjs](file:///c:/Users/Dell/Downloads/opensource/_validation_spike/tests/async_race.test.mjs) — Node.js `pbkdf2` libuv-threadpool initialization racing an 18ms SLA timer.
  2. [_validation_spike/tests/test_port_race.py](file:///c:/Users/Dell/Downloads/opensource/_validation_spike/tests/test_port_race.py) — Python `unittest` binding hardcoded TCP port `18923`.

### Actual Observed Output (`python _validation_spike/run_spike.py`)

```text
=== 1. NORMAL SEQUENTIAL RUNS (10x) ===
[NORMAL  ] node:async_race: 9/10 passed, 1/10 failed (90.0% pass), total=1800.1ms
[NORMAL  ] py:port_race: 10/10 passed, 0/10 failed (100.0% pass), total=1723.7ms

=== 2. STRESSED RUNS (6 workers + 4 CPU burn procs + env jitter, 24x) ===
[STRESSED] node:async_race: 0/24 passed, 24/24 failed (fail_rate=100.0%), first_repro=477.7ms, binomial_conf_100=1.0000
[STRESSED] py:port_race: 4/24 passed, 20/24 failed (fail_rate=83.3%), first_repro=341.1ms, binomial_conf_100=1.0000

=== 3. ANTI-CHEAT PROOF GATE SIMULATION ===
[GATE JS ] allowed=False, rejected_reasons=['assertion count dropped (2 -> 1)', 'added setTimeout/delay() call (1 -> 2)']
[GATE PY ] allowed=False, rejected_reasons=['assertion count dropped (1 -> 0)', 'added time.sleep() call (1 -> 2)']
```

### Key Takeaways from the Spike
- **Stress reproduction works:** `py:port_race` went from **100.0% pass (10/10)** to **83.3% fail (20/24)** with first reproduction in **341.1ms**. `node:async_race` went from **90.0% pass (9/10)** to **100.0% fail (24/24)** with first reproduction in **477.7ms**.
- **Binomial confidence math:** Using $1 - (1 - p)^{100}$, both reproduced failure rates ($p=1.0$ and $p=0.833$) yield $1.0000$ detection probability over 100 stressed runs; conversely, passing $100/100$ stressed runs bounds any remaining failure rate $p < 2.95\%$ at 95% confidence ($1 - 0.05^{1/100}$).
- **Anti-cheat Proof Gate works:** Both simulated agent cheats (deleting an assertion and inserting `delay()`/`time.sleep()`) were deterministically rejected before any test re-run was accepted.

---

## 5. Top 5 Technical & Adoption Risks

1. **Runner Flag Fragmentation Across Ecosystems:** Zero-config wrapping of `vitest`, `jest`, `pytest`, `cargo test`, `go test`, and `playwright` requires translating shuffle, worker-count, and single-test filter flags cleanly—or falling back to outer process-level concurrency when a runner lacks native shuffle.
2. **Playwright / E2E Latency & OOM:** Running 100 stressed iterations of a 20–40s browser test is unusable sequentially (33–66 minutes) and OOMs laptops if run 8x in parallel. Requires **adaptive run budgets** (e.g., time-boxed or SPRT early-stopping) and targeting individual failing specs rather than whole suites.
3. **Cross-OS Process & Socket Differences (Windows/macOS/Linux):** Windows socket `TIME_WAIT` / `SO_EXCLUSIVEADDRUSE`, process-tree termination (killing spawned child browsers/workers cleanly), and `TZ` / locale env propagation behave differently across OSes.
4. **AST Proof Gate False Positives:** Legitimate fixes sometimes replace a brittle `sleep(500)` with a `waitFor()` / `eventually()` polling helper, or extract repeated assertions into a helper function. A naive "assertion count cannot decrease in this file" rule would reject valid refactors unless it uses **tree-sitter AST diffing** with an explicit `--allow-refactor` / helper-aware check.
5. **Positioning & `*-anything` Clone Fatigue:** `EL4CTEO/anything-anything` already exists, and `Trunk`/`CircleCI` have MCP servers. If `flake-anything` looks like a thin `for i in 1..100` loop, developers will ignore it. Adoption depends on leading with the **two unique wedges**: (a) deterministic local reproduction via contention/jitter, and (b) the **AI Agent Anti-Cheat Proof Gate**.

---

## 6. Final Recommendation: **GO** (with Sharp Scope Discipline)

**Verdict: GO.**

**Why:**
- **Clear White Space:** No existing tool combines local-first, cross-language active stress reproduction with an AST-based Anti-Cheat Proof Gate for AI coding agents.
- **2027 Timing:** Agent reward-hacking ("testwashing") and CI burn are top-of-mind problems in late 2026, and `flake-anything` is available on GitHub, `crates.io`, and `npm`.
- **Empirical Proof:** The spike demonstrated sub-500ms reproduction of tests that pass 90–100% sequentially, plus deterministic rejection of assertion-deletion and sleep-insertion cheats.

**Required Scope Guardrails for v0.1:**
1. **Use `flake-anything`** as the primary package/repo name (reserve `flakeproof` as backup; avoid `deflake` due to `deflake-rs`/`deflaky-cli` collisions).
2. **Target a single test / spec first** (`flake-anything repro -- <cmd>`) rather than whole-suite 100x runs, with adaptive run counts (100x default for fast unit tests, time-budgeted/SPRT for slow E2E).
3. **Build the AST Proof Gate with `tree-sitter`** (Rust crates for JS/TS, Python, Rust, Go) so it catches deleted/weakened assertions, added `sleep`/`setTimeout`, and `skip`/`retry` wrappers while minimizing false positives on `waitFor` helpers.
