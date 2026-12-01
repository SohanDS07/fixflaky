use anyhow::Result;
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct RunOutcome {
    pub success: bool,
    pub timed_out: bool,
    pub output: String,
}

/// Kills an entire process tree given the root PID (time-boxed to 2s so it never hangs).
pub async fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/T", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = tokio::time::timeout(Duration::from_secs(2), cmd.status()).await;
    }
    #[cfg(unix)]
    {
        let neg_pid = format!("-{pid}");
        let mut cmd = Command::new("kill");
        cmd.args(["-KILL", &neg_pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = tokio::time::timeout(Duration::from_secs(2), cmd.status()).await;
    }
}

/// Spawns `program` with `args` & `env`, enforces `timeout`, and cleans up the full process tree
/// on timeout or cancellation.
pub async fn run_command_isolated(
    program: &str,
    args: &[String],
    env: &HashMap<String, String>,
    timeout: Duration,
    cancel: Arc<AtomicBool>,
) -> Result<RunOutcome> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .envs(env)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    {
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        cmd.process_group(0);
    }

    let mut child = cmd.spawn()?;
    let pid = child.id();

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let out_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stdout_pipe {
            let _ = p.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stderr_pipe {
            let _ = p.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let deadline = tokio::time::Instant::now() + timeout;

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.start_kill();
            if let Some(p) = pid {
                kill_process_tree(p).await;
            }
            out_task.abort();
            err_task.abort();
            return Ok(RunOutcome {
                success: false,
                timed_out: false,
                output: "cancelled".to_string(),
            });
        }

        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            let _ = child.start_kill();
            if let Some(p) = pid {
                kill_process_tree(p).await;
            }
            out_task.abort();
            err_task.abort();
            return Ok(RunOutcome {
                success: false,
                timed_out: true,
                output: format!("timed out after {}s (process tree killed)", timeout.as_secs()),
            });
        }

        let step = remaining.min(Duration::from_millis(50));
        tokio::select! {
            status_res = child.wait() => {
                let status = status_res?;
                let mut combined = out_task.await.unwrap_or_default();
                let err_str = err_task.await.unwrap_or_default();
                if !err_str.is_empty() {
                    if !combined.is_empty() {
                        combined.push('\n');
                    }
                    combined.push_str(&err_str);
                }
                return Ok(RunOutcome {
                    success: status.success(),
                    timed_out: false,
                    output: combined,
                });
            }
            _ = tokio::time::sleep(step) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn timeout_kills_child_process_tree() {
        let cancel = Arc::new(AtomicBool::new(false));
        let env = HashMap::new();

        #[cfg(windows)]
        let (prog, args) = (
            "node".to_string(),
            vec!["-e".into(), "setTimeout(() => {}, 30000)".into()],
        );
        #[cfg(unix)]
        let (prog, args) = (
            "sh".to_string(),
            vec!["-c".into(), "sleep 30 & wait".into()],
        );

        let res = run_command_isolated(&prog, &args, &env, Duration::from_millis(250), cancel)
            .await
            .unwrap();
        assert!(!res.success);
        assert!(res.timed_out);
    }
}
