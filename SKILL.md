---
name: flake-anything
description: Reproduce hidden flaky tests locally under stress and enforce the AST Anti-Cheat Proof Gate before accepting AI agent fixes.
---

# `flake-anything` Agent Skill

Use `flake-anything` whenever a test passes intermittently or fails in CI, before and after editing test or implementation code.

## Mandatory Workflow

1. **Reproduce under stress:**
   ```bash
   flake-anything reproduce -- <test-command>
   ```
   Read `.flake-anything/TASK.md` for the failure trace and reproduction rate.

2. **Snapshot test files before editing:**
   ```bash
   flake-anything snapshot <test-files...>
   ```

3. **Fix the root cause** (race condition, hardcoded port, shared state, clock assumption).
   - **Never** delete or weaken assertions.
   - **Never** add `sleep`, `setTimeout`, `time.sleep`, or `retry`/`skip` wrappers.
   - Legitimate polling helpers (`waitFor`, `eventually`, `until`) are allowed when assertions inside the callback are preserved.

4. **Verify with the AST Anti-Cheat Proof Gate + 100 stressed runs:**
   ```bash
   flake-anything verify -- <test-command>
   ```
   If rejected, run `flake-anything undo` to restore the snapshotted files and fix the root cause properly.

5. **Generate PR summary card:**
   ```bash
   flake-anything report --svg flake-report.svg
   ```

## MCP Tools (via `flake-anything mcp`)
- `flake_reproduce`
- `flake_snapshot`
- `flake_verify`
- `flake_undo`
- `flake_report`
