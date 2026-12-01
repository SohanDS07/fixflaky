use anyhow::Result;
use flake_core::{
    load_state, run_stress, save_state, write_agent_task, StressConfig, TestCommand,
};
use flake_gate::{create_snapshot, restore_snapshot, verify_snapshots};
use flake_report::{render_markdown, render_svg};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub async fn serve_stdio() -> Result<()> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut lines = BufReader::new(stdin).lines();
    let cwd = std::env::current_dir()?;

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                write_json_line(&mut stdout, &err_resp).await?;
                continue;
            }
        };

        // Notifications have no `id` and must not receive a response.
        if req.get("id").is_none() || req.get("id") == Some(&Value::Null) && req.get("method").and_then(|m| m.as_str()).map(|m| m.starts_with("notifications/")).unwrap_or(false) {
            continue;
        }

        let resp = handle_request(&req, &cwd).await;
        write_json_line(&mut stdout, &resp).await?;
    }

    Ok(())
}

async fn write_json_line(stdout: &mut tokio::io::Stdout, val: &Value) -> Result<()> {
    let mut s = serde_json::to_string(val)?;
    s.push('\n');
    stdout.write_all(s.as_bytes()).await?;
    stdout.flush().await?;
    Ok(())
}

pub async fn handle_request(req: &Value, root: &Path) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "flake-anything",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": [
                    {
                        "name": "flake_reproduce",
                        "description": "Stress-run a test command with parallel workers, CPU contention, and env jitter to reproduce flaky failures.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "command": { "type": "array", "items": { "type": "string" }, "description": "Test command tokens, e.g. [\"node\", \"--test\", \"a.mjs\"]" },
                                "workers": { "type": "integer", "default": 6 },
                                "runs": { "type": "integer", "default": 30 },
                                "budget_secs": { "type": "integer" }
                            },
                            "required": ["command"]
                        }
                    },
                    {
                        "name": "flake_snapshot",
                        "description": "Snapshot test files (SHA-256 + tree-sitter AST fingerprint) before editing code.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "paths": { "type": "array", "items": { "type": "string" } }
                            },
                            "required": ["paths"]
                        }
                    },
                    {
                        "name": "flake_verify",
                        "description": "Run AST anti-cheat gate against snapshots and verify the fix under stressed runs.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "command": { "type": "array", "items": { "type": "string" } },
                                "runs": { "type": "integer", "default": 100 },
                                "workers": { "type": "integer", "default": 6 },
                                "budget_secs": { "type": "integer" },
                                "allow_refactor": { "type": "boolean", "default": false }
                            },
                            "required": ["command"]
                        }
                    },
                    {
                        "name": "flake_undo",
                        "description": "Restore snapshotted test files byte-for-byte.",
                        "inputSchema": { "type": "object", "properties": {} }
                    },
                    {
                        "name": "flake_report",
                        "description": "Generate Markdown and optional SVG PR summary card from the current verification state.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "svg_path": { "type": "string" }
                            }
                        }
                    }
                ]
            }
        }),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call_tool(name, &args, root).await {
                Ok(payload) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&payload).unwrap_or_default() }],
                        "isError": false
                    }
                }),
                Err(e) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": format!("Error: {e}") }],
                        "isError": true
                    }
                }),
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        }),
    }
}

async fn call_tool(name: &str, args: &Value, root: &Path) -> Result<Value> {
    match name {
        "flake_reproduce" => {
            let cmd_tokens = extract_string_array(args, "command")?;
            let tc = TestCommand::parse(&cmd_tokens)
                .ok_or_else(|| anyhow::anyhow!("empty command"))?;
            let mut cfg = StressConfig::default();
            if let Some(w) = args.get("workers").and_then(|v| v.as_u64()) {
                cfg.workers = w as usize;
            }
            cfg.runs = args.get("runs").and_then(|v| v.as_u64()).unwrap_or(30) as usize;
            cfg.budget_secs = args.get("budget_secs").and_then(|v| v.as_u64());

            let summary = run_stress(&tc, &cfg).await?;
            let mut st = load_state(root);
            st.reproduced = Some(summary.clone());
            save_state(root, &st)?;
            let _ = write_agent_task(root, &summary);
            Ok(serde_json::to_value(summary)?)
        }
        "flake_snapshot" => {
            let paths: Vec<PathBuf> = extract_string_array(args, "paths")?
                .into_iter()
                .map(PathBuf::from)
                .collect();
            let manifest = create_snapshot(root, &paths)?;
            Ok(serde_json::to_value(manifest)?)
        }
        "flake_verify" => {
            let cmd_tokens = extract_string_array(args, "command")?;
            let tc = TestCommand::parse(&cmd_tokens)
                .ok_or_else(|| anyhow::anyhow!("empty command"))?;
            let allow_refactor = args
                .get("allow_refactor")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let gate = verify_snapshots(root, allow_refactor)?;
            if !gate.passed {
                let mut st = load_state(root);
                st.gate_passed = Some(false);
                st.gate_notes = gate.violations.iter().map(|v| format!("{}: {}", v.file, v.reason)).collect();
                save_state(root, &st)?;
                return Ok(json!({ "gate": gate, "verified": null }));
            }

            let mut cfg = StressConfig::default();
            if let Some(w) = args.get("workers").and_then(|v| v.as_u64()) {
                cfg.workers = w as usize;
            }
            cfg.runs = args.get("runs").and_then(|v| v.as_u64()).unwrap_or(100) as usize;
            cfg.budget_secs = args.get("budget_secs").and_then(|v| v.as_u64());

            let summary = run_stress(&tc, &cfg).await?;
            let mut st = load_state(root);
            st.gate_passed = Some(true);
            st.gate_notes = gate.notes.clone();
            st.verified = Some(summary.clone());
            save_state(root, &st)?;
            Ok(json!({ "gate": gate, "verified": summary }))
        }
        "flake_undo" => {
            let restored = restore_snapshot(root)?;
            let list: Vec<String> = restored.iter().map(|p| p.display().to_string()).collect();
            Ok(json!({ "restored": list }))
        }
        "flake_report" => {
            let st = load_state(root);
            let md = render_markdown(&st);
            let svg = render_svg(&st);
            if let Some(svg_path) = args.get("svg_path").and_then(|v| v.as_str()) {
                let target = root.join(svg_path);
                std::fs::write(&target, &svg)?;
            }
            Ok(json!({ "markdown": md, "svg": svg }))
        }
        _ => anyhow::bail!("unknown tool: {name}"),
    }
}

fn extract_string_array(args: &Value, key: &str) -> Result<Vec<String>> {
    let arr = args
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow::anyhow!("missing array argument `{key}`"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let s = item
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("non-string element in `{key}`"))?;
        out.push(s.to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mcp_initialize_and_tools_list_work() {
        let root = std::env::temp_dir();
        let init_req = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} });
        let init_resp = handle_request(&init_req, &root).await;
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "flake-anything");

        let list_req = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
        let list_resp = handle_request(&list_req, &root).await;
        let tools = list_resp["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 5);
    }
}
