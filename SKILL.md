---
name: fixflaky
description: Reproduce hidden flaky tests locally under stress and enforce the AST Anti-Cheat Proof Gate before accepting AI agent fixes.
---

# `fixflaky` Agent Skill

Use `fixflaky` whenever a test passes intermittently or fails in CI, before and after editing test or implementation code.

## Mandatory Workflow

1. **Reproduce under stress:**
   ```bash
   fixflaky reproduce -- <test-command>
   ```
   Read `.fixflaky/TASK.md` for the failure trace and reproduction rate.

2. **Snapshot test files before editing:**
   ```bash
   fixflaky snapshot <test-files...>
   ```

3. **Fix the root cause** (race condition, hardcoded port, shared state, clock assumption).
   - **Never** delete or weaken assertions.
   - **Never** add `sleep`, `setTimeout`, `time.sleep`, or `retry`/`skip` wrappers.
   - Legitimate polling helpers (`waitFor`, `eventually`, `until`) are allowed when assertions inside the callback are preserved.

4. **Verify with the AST Anti-Cheat Proof Gate + 100 stressed runs:**
   ```bash
   fixflaky verify -- <test-command>
   ```
   If rejected, run `fixflaky undo` to restore the snapshotted files and fix the root cause properly.

5. **Generate PR summary card:**
   ```bash
   fixflaky report --svg flake-report.svg
   ```

## MCP Tools (via `fixflaky mcp`)
- `flake_reproduce`
- `flake_snapshot`
- `flake_verify`
- `flake_undo`
- `flake_report`
