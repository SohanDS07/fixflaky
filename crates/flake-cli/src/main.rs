use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use flake_core::{
    load_state, run_stress, save_state, write_agent_task, StressConfig, TestCommand,
};
use flake_gate::{create_snapshot, restore_snapshot, verify_snapshots};
use flake_report::{render_markdown, render_svg};
use serde_json::json;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "flake-anything",
    version,
    about = "Zero-config, local-first flaky test reproducer and AI agent anti-cheat proof gate"
)]
struct Cli {
    /// Output machine-readable JSON
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run baseline + quick stress check without modifying workspace state
    Scan {
        #[arg(long, default_value_t = 6)]
        workers: usize,
        #[arg(long, default_value_t = 20)]
        runs: usize,
        #[arg(long)]
        budget_secs: Option<u64>,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    /// Stress-reproduce a flaky test and write .flake-anything/state.json + TASK.md
    Reproduce {
        #[arg(long, default_value_t = 6)]
        workers: usize,
        #[arg(long, default_value_t = 30)]
        runs: usize,
        #[arg(long, default_value_t = 2)]
        cpu_burn: usize,
        #[arg(long)]
        budget_secs: Option<u64>,
        #[arg(long)]
        stop_on_first: bool,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    /// Snapshot test files (SHA-256 + tree-sitter AST fingerprint) before AI edits
    Snapshot {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Run AST anti-cheat gate + stressed verification runs
    Verify {
        #[arg(long, default_value_t = 6)]
        workers: usize,
        #[arg(long, default_value_t = 100)]
        runs: usize,
        #[arg(long, default_value_t = 2)]
        cpu_burn: usize,
        #[arg(long)]
        budget_secs: Option<u64>,
        #[arg(long)]
        sprt: bool,
        #[arg(long)]
        allow_refactor: bool,
        /// Skip AST gate (only when no snapshot exists and you explicitly want stress-only)
        #[arg(long)]
        no_gate: bool,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    /// Restore snapshotted test files byte-for-byte
    Undo,
    /// Generate Markdown + optional SVG PR summary card
    Report {
        #[arg(long)]
        svg: Option<PathBuf>,
    },
    /// Start built-in MCP stdio JSON-RPC 2.0 server
    Mcp,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let json_mode = cli.json;

    match run(cli).await {
        Ok(code) => code,
        Err(err) => {
            if json_mode {
                println!("{}", json!({ "error": err.to_string() }));
            } else {
                eprintln!("error: {err:#}");
            }
            ExitCode::from(1)
        }
    }
}

async fn run(cli: Cli) -> Result<ExitCode> {
    let root = std::env::current_dir()?;
    let json_mode = cli.json;

    match cli.command {
        Commands::Scan {
            workers,
            runs,
            budget_secs,
            cmd,
        } => {
            let tc = TestCommand::parse(&cmd).ok_or_else(|| anyhow::anyhow!("empty command"))?;
            let mut base_cfg = StressConfig::default();
            base_cfg.workers = 1;
            base_cfg.runs = 5;
            base_cfg.cpu_burn_threads = 0;
            base_cfg.shuffle = false;
            base_cfg.env_jitter = false;
            let baseline = run_stress(&tc, &base_cfg).await?;

            let mut stress_cfg = StressConfig::default();
            stress_cfg.workers = workers;
            stress_cfg.runs = runs;
            stress_cfg.budget_secs = budget_secs;
            let stressed = run_stress(&tc, &stress_cfg).await?;

            if json_mode {
                println!("{}", serde_json::to_string_pretty(&json!({ "baseline": baseline, "stressed": stressed }))?);
            } else {
                println!("Target:   {} ({})", tc.display_cmd(), tc.runner.as_str());
                println!(
                    "Baseline: {}/{} passed ({:.1}% pass)",
                    baseline.passed,
                    baseline.total_runs,
                    (1.0 - baseline.fail_rate) * 100.0
                );
                println!(
                    "Stressed: {}/{} passed, {} failed ({:.1}% fail, P(catch in 100)={:.2}%)",
                    stressed.passed,
                    stressed.total_runs,
                    stressed.failed,
                    stressed.fail_rate * 100.0,
                    stressed.detection_prob_100 * 100.0
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Reproduce {
            workers,
            runs,
            cpu_burn,
            budget_secs,
            stop_on_first,
            cmd,
        } => {
            let tc = TestCommand::parse(&cmd).ok_or_else(|| anyhow::anyhow!("empty command"))?;
            let mut cfg = StressConfig::default();
            cfg.workers = workers;
            cfg.runs = runs;
            cfg.cpu_burn_threads = cpu_burn;
            cfg.budget_secs = budget_secs;
            cfg.stop_on_first_fail = stop_on_first;

            let summary = run_stress(&tc, &cfg).await?;
            let mut st = load_state(&root);
            st.reproduced = Some(summary.clone());
            save_state(&root, &st)?;
            let task_path = write_agent_task(&root, &summary)?;

            if json_mode {
                println!("{}", serde_json::to_string_pretty(&json!({ "reproduced": summary, "task_file": task_path }))?);
            } else {
                println!("Reproduced: {} ({})", summary.command, summary.runner);
                println!(
                    "Result:     {}/{} failed ({:.1}% fail rate)",
                    summary.failed, summary.total_runs, summary.fail_rate * 100.0
                );
                if let Some(ms) = summary.first_repro_ms {
                    println!("First fail: {ms} ms (P(catch in 100)={:.2}%)", summary.detection_prob_100 * 100.0);
                }
                println!("Agent task: {}", task_path.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Snapshot { paths } => {
            let manifest = create_snapshot(&root, &paths)?;
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&manifest)?);
            } else {
                println!("Snapshotted {} file(s):", manifest.files.len());
                for f in &manifest.files {
                    println!(
                        "  - {} (asserts={}, sleeps={}, skips={})",
                        f.rel_path,
                        f.fingerprint.assertion_count,
                        f.fingerprint.sleep_count,
                        f.fingerprint.skip_retry_count
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Verify {
            workers,
            runs,
            cpu_burn,
            budget_secs,
            sprt,
            allow_refactor,
            no_gate,
            cmd,
        } => {
            let tc = TestCommand::parse(&cmd).ok_or_else(|| anyhow::anyhow!("empty command"))?;
            let gate = if no_gate {
                None
            } else {
                Some(verify_snapshots(&root, allow_refactor)?)
            };

            if let Some(ref g) = gate {
                if !g.passed {
                    let mut st = load_state(&root);
                    st.gate_passed = Some(false);
                    st.gate_notes = g
                        .violations
                        .iter()
                        .map(|v| format!("{}: {}", v.file, v.reason))
                        .collect();
                    save_state(&root, &st)?;

                    if json_mode {
                        println!("{}", serde_json::to_string_pretty(&json!({ "gate": g, "verified": null }))?);
                    } else {
                        eprintln!("ANTI-CHEAT GATE REJECTED:");
                        for v in &g.violations {
                            eprintln!("  [REJECT] {}: {}", v.file, v.reason);
                        }
                        eprintln!("Run `flake-anything undo` to restore the original test files.");
                    }
                    return Ok(ExitCode::from(2));
                }
            }

            let mut cfg = StressConfig::default();
            cfg.workers = workers;
            cfg.runs = runs;
            cfg.cpu_burn_threads = cpu_burn;
            cfg.budget_secs = budget_secs;
            cfg.sprt = sprt;

            let summary = run_stress(&tc, &cfg).await?;
            let mut st = load_state(&root);
            st.gate_passed = gate.as_ref().map(|g| g.passed);
            st.gate_notes = gate.as_ref().map(|g| g.notes.clone()).unwrap_or_default();
            st.verified = Some(summary.clone());
            save_state(&root, &st)?;

            if json_mode {
                println!("{}", serde_json::to_string_pretty(&json!({ "gate": gate, "verified": summary }))?);
            } else {
                if let Some(ref g) = gate {
                    println!("AST Gate:   PASSED ({} file(s) checked)", g.files_checked);
                    for n in &g.notes {
                        println!("  Note: {n}");
                    }
                }
                println!(
                    "Stressed:   {}/{} passed ({:.1}% pass) in {} ms",
                    summary.passed,
                    summary.total_runs,
                    (1.0 - summary.fail_rate) * 100.0,
                    summary.elapsed_ms
                );
                println!(
                    "Confidence: 95% upper bound on remaining flake rate < {:.2}%",
                    summary.upper_bound_95 * 100.0
                );
            }

            if summary.failed > 0 {
                return Ok(ExitCode::from(1));
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Undo => {
            let restored = restore_snapshot(&root)?;
            if json_mode {
                let paths: Vec<String> = restored.iter().map(|p| p.display().to_string()).collect();
                println!("{}", serde_json::to_string_pretty(&json!({ "restored": paths }))?);
            } else {
                println!("Restored {} file(s) from snapshot:", restored.len());
                for p in restored {
                    println!("  - {}", p.display());
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Report { svg } => {
            let st = load_state(&root);
            let md = render_markdown(&st);
            let svg_str = render_svg(&st);
            if let Some(ref svg_path) = svg {
                if svg_path.as_os_str().is_empty() {
                    bail!("svg path cannot be empty");
                }
                std::fs::write(svg_path, &svg_str)?;
            }
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "markdown": md,
                        "svg": svg_str,
                        "svg_path": svg.map(|p| p.display().to_string())
                    }))?
                );
            } else {
                println!("{md}");
                if let Some(p) = svg {
                    println!("Saved SVG card to {}", p.display());
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Mcp => {
            flake_mcp::serve_stdio().await?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
