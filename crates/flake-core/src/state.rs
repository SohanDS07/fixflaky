use crate::stats::StressSummary;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const STATE_DIR: &str = ".flake-anything";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspaceState {
    pub baseline: Option<StressSummary>,
    pub reproduced: Option<StressSummary>,
    pub verified: Option<StressSummary>,
    pub gate_passed: Option<bool>,
    pub gate_notes: Vec<String>,
}

pub fn state_dir(root: &Path) -> PathBuf {
    root.join(STATE_DIR)
}

pub fn load_state(root: &Path) -> WorkspaceState {
    let p = state_dir(root).join("state.json");
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_state(root: &Path, state: &WorkspaceState) -> Result<()> {
    let dir = state_dir(root);
    fs::create_dir_all(&dir)?;
    let json = serde_json::to_string_pretty(state)?;
    fs::write(dir.join("state.json"), json)?;
    Ok(())
}

pub fn write_agent_task(root: &Path, summary: &StressSummary) -> Result<PathBuf> {
    let dir = state_dir(root);
    fs::create_dir_all(&dir)?;
    let task_path = dir.join("TASK.md");
    let trace = summary
        .sample_failure_output
        .as_deref()
        .unwrap_or("(no failure output captured)");
    let content = format!(
        "# Flaky Test Fix Task\n\n\
         - **Command:** `{}`\n\
         - **Runner:** `{}`\n\
         - **Reproduced Failure Rate:** {:.1}% ({}/{} failed)\n\
         - **Time to First Reproduction:** {} ms\n\n\
         ## Rules (Enforced by `flake-anything verify`)\n\
         1. Run `flake-anything snapshot <test-files...>` before editing.\n\
         2. Fix the root cause (race condition, port collision, shared state, or clock assumption).\n\
         3. Do NOT delete/weaken assertions, add `sleep`/`setTimeout`, or add `skip`/`retry` wrappers — the AST Proof Gate will reject and revert them.\n\
         4. Run `flake-anything verify -- {}` to prove the fix passes under stress.\n\n\
         ## Sample Failure Output\n\n```text\n{}\n```\n",
        summary.command,
        summary.runner,
        summary.fail_rate * 100.0,
        summary.failed,
        summary.total_runs,
        summary.first_repro_ms.unwrap_or(summary.elapsed_ms),
        summary.command,
        trace
    );
    fs::write(&task_path, content)?;
    Ok(task_path)
}
