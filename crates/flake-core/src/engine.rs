use crate::process::run_command_isolated;
use crate::runner::TestCommand;
use crate::stats::{sprt_decision, SprtDecision, StressSummary};
use anyhow::Result;
use rand::Rng;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct StressConfig {
    pub workers: usize,
    pub runs: usize,
    pub cpu_burn_threads: usize,
    pub timeout_secs: u64,
    pub budget_secs: Option<u64>,
    pub stop_on_first_fail: bool,
    pub sprt: bool,
    pub shuffle: bool,
    pub env_jitter: bool,
}

impl Default for StressConfig {
    fn default() -> Self {
        Self {
            workers: std::thread::available_parallelism()
                .map(|n| n.get().clamp(2, 8))
                .unwrap_or(4),
            runs: 100,
            cpu_burn_threads: 2,
            timeout_secs: 30,
            budget_secs: None,
            stop_on_first_fail: false,
            sprt: false,
            shuffle: true,
            env_jitter: true,
        }
    }
}

pub async fn run_stress(cmd: &TestCommand, cfg: &StressConfig) -> Result<StressSummary> {
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_sig = Arc::clone(&cancel);
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            cancel_sig.store(true, Ordering::Relaxed);
        }
    });

    // Optional light CPU contention threads
    let stop_burn = Arc::new(AtomicBool::new(false));
    let mut burn_handles = Vec::new();
    for _ in 0..cfg.cpu_burn_threads {
        let stop = Arc::clone(&stop_burn);
        burn_handles.push(std::thread::spawn(move || {
            let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
            while !stop.load(Ordering::Relaxed) {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                std::hint::black_box(x);
            }
        }));
    }

    let start = Instant::now();
    let next_run = Arc::new(AtomicUsize::new(0));
    let passed = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicUsize::new(0));
    let first_repro_ms = Arc::new(Mutex::new(None::<u64>));
    let sample_fail = Arc::new(Mutex::new(None::<String>));
    let stop_reason = Arc::new(Mutex::new(None::<String>));

    let mut handles = Vec::new();
    for _ in 0..cfg.workers.max(1) {
        let cmd = cmd.clone();
        let cfg = cfg.clone();
        let cancel = Arc::clone(&cancel);
        let next_run = Arc::clone(&next_run);
        let passed = Arc::clone(&passed);
        let failed = Arc::clone(&failed);
        let first_repro_ms = Arc::clone(&first_repro_ms);
        let sample_fail = Arc::clone(&sample_fail);
        let stop_reason = Arc::clone(&stop_reason);

        handles.push(tokio::spawn(async move {
            loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if let Some(budget) = cfg.budget_secs {
                    if start.elapsed().as_secs() >= budget {
                        let mut r = stop_reason.lock().unwrap();
                        if r.is_none() {
                            *r = Some(format!("time budget ({budget}s) reached"));
                        }
                        break;
                    }
                }
                let run_idx = next_run.fetch_add(1, Ordering::SeqCst);
                if run_idx >= cfg.runs {
                    break;
                }

                let seed: u64 = rand::thread_rng().gen();
                let args = cmd.build_iteration_args(cfg.shuffle, seed);
                let env = TestCommand::iteration_env(seed, run_idx, cfg.env_jitter);

                let outcome = run_command_isolated(
                    &cmd.program,
                    &args,
                    &env,
                    Duration::from_secs(cfg.timeout_secs),
                    Arc::clone(&cancel),
                )
                .await;

                match outcome {
                    Ok(out) if out.success => {
                        passed.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(out) => {
                        failed.fetch_add(1, Ordering::Relaxed);
                        let ms = start.elapsed().as_millis() as u64;
                        {
                            let mut fr = first_repro_ms.lock().unwrap();
                            if fr.is_none() {
                                *fr = Some(ms.max(1));
                            }
                        }
                        {
                            let mut sf = sample_fail.lock().unwrap();
                            if sf.is_none() {
                                let snippet: String = out.output.chars().take(1200).collect();
                                *sf = Some(snippet);
                            }
                        }
                        if cfg.stop_on_first_fail {
                            let mut r = stop_reason.lock().unwrap();
                            if r.is_none() {
                                *r = Some("reproduced failure".to_string());
                            }
                            cancel.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                    Err(e) => {
                        failed.fetch_add(1, Ordering::Relaxed);
                        let mut sf = sample_fail.lock().unwrap();
                        if sf.is_none() {
                            *sf = Some(format!("spawn error: {e}"));
                        }
                    }
                }

                if cfg.sprt {
                    let p = passed.load(Ordering::Relaxed);
                    let f = failed.load(Ordering::Relaxed);
                    match sprt_decision(p, f, 0.005, 0.10) {
                        SprtDecision::AcceptStable => {
                            let mut r = stop_reason.lock().unwrap();
                            if r.is_none() {
                                *r = Some(format!("SPRT accepted stability after {p} passes"));
                            }
                            cancel.store(true, Ordering::Relaxed);
                            break;
                        }
                        SprtDecision::RejectFlaky => {
                            let mut r = stop_reason.lock().unwrap();
                            if r.is_none() {
                                *r = Some(format!("SPRT rejected as flaky ({f} failures)"));
                            }
                            cancel.store(true, Ordering::Relaxed);
                            break;
                        }
                        SprtDecision::Continue => {}
                    }
                }
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    stop_burn.store(true, Ordering::Relaxed);
    for h in burn_handles {
        let _ = h.join();
    }

    let p_count = passed.load(Ordering::Relaxed);
    let f_count = failed.load(Ordering::Relaxed);
    let elapsed_ms = start.elapsed().as_millis() as u64;
    let first_repro = *first_repro_ms.lock().unwrap();
    let sample = sample_fail.lock().unwrap().clone();
    let reason = stop_reason.lock().unwrap().clone();

    Ok(StressSummary::from_counts(
        cmd.display_cmd(),
        cmd.runner.as_str().to_string(),
        p_count,
        f_count,
        elapsed_ms,
        first_repro,
        reason,
        sample,
    ))
}
