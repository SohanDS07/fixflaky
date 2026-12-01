use flake_core::WorkspaceState;

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn truncate(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_len.saturating_sub(3)).collect();
        format!("{head}...")
    }
}

pub fn render_markdown(state: &WorkspaceState) -> String {
    let cmd = state
        .verified
        .as_ref()
        .or(state.reproduced.as_ref())
        .or(state.baseline.as_ref())
        .map(|s| s.command.as_str())
        .unwrap_or("unknown");

    let repro_line = match &state.reproduced {
        Some(r) => format!(
            "{:.1}% fail ({}/{}), first repro in {} ms",
            r.fail_rate * 100.0,
            r.failed,
            r.total_runs,
            r.first_repro_ms.unwrap_or(r.elapsed_ms)
        ),
        None => "Not recorded".to_string(),
    };

    let gate_line = match state.gate_passed {
        Some(true) => "PASSED (no deleted assertions, added sleeps, or skip/retry cheats)".to_string(),
        Some(false) => "REJECTED (anti-cheat violation detected)".to_string(),
        None => "Not run".to_string(),
    };

    let verify_line = match &state.verified {
        Some(v) => format!(
            "{}/{} passed ({:.1}% pass), 95% upper flake bound < {:.2}%",
            v.passed,
            v.total_runs,
            (1.0 - v.fail_rate) * 100.0,
            v.upper_bound_95 * 100.0
        ),
        None => "Not run".to_string(),
    };

    format!(
        "## `flake-anything` Verification Report\n\n\
         | Metric | Result |\n\
         | :--- | :--- |\n\
         | **Target** | `{cmd}` |\n\
         | **Reproduced Flake** | {repro_line} |\n\
         | **AST Anti-Cheat Gate** | {gate_line} |\n\
         | **Post-Fix Stress Proof** | {verify_line} |\n"
    )
}

pub fn render_svg(state: &WorkspaceState) -> String {
    let cmd = state
        .verified
        .as_ref()
        .or(state.reproduced.as_ref())
        .or(state.baseline.as_ref())
        .map(|s| s.command.as_str())
        .unwrap_or("flake-anything");

    let before_str = match &state.reproduced {
        Some(r) => format!(
            "{:.1}% fail ({}/{}) in {}ms",
            r.fail_rate * 100.0,
            r.failed,
            r.total_runs,
            r.first_repro_ms.unwrap_or(r.elapsed_ms)
        ),
        None => "N/A".to_string(),
    };

    let (gate_str, gate_color) = match state.gate_passed {
        Some(true) => ("AST GATE PASSED", "#22c55e"),
        Some(false) => ("AST GATE REJECTED", "#ef4444"),
        None => ("AST GATE PENDING", "#94a3b8"),
    };

    let after_str = match &state.verified {
        Some(v) => format!(
            "{}/{} passed  |  95% UCB &lt; {:.2}%",
            v.passed,
            v.total_runs,
            v.upper_bound_95 * 100.0
        ),
        None => "Pending verification".to_string(),
    };

    let cmd_escaped = xml_escape(&truncate(cmd, 58));
    let before_escaped = xml_escape(&before_str);

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="680" height="220" viewBox="0 0 680 220" role="img" aria-label="flake-anything verification card">
  <rect width="680" height="220" rx="12" fill="#0f172a" stroke="#1e293b" stroke-width="1.5"/>
  <text x="24" y="36" fill="#f8fafc" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="16" font-weight="700">flake-anything</text>
  <rect x="492" y="18" width="164" height="26" rx="13" fill="#1e293b" stroke="{gate_color}" stroke-width="1.2"/>
  <text x="574" y="35" text-anchor="middle" fill="{gate_color}" font-family="ui-sans-serif, system-ui, sans-serif" font-size="11" font-weight="700">{gate_str}</text>
  <text x="24" y="64" fill="#94a3b8" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="12">$ {cmd_escaped}</text>
  <line x1="24" y1="80" x2="656" y2="80" stroke="#1e293b" stroke-width="1"/>
  <text x="24" y="110" fill="#94a3b8" font-family="ui-sans-serif, system-ui, sans-serif" font-size="12">BEFORE (REPRODUCED UNDER STRESS)</text>
  <text x="24" y="132" fill="#f97316" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="15" font-weight="700">{before_escaped}</text>
  <text x="24" y="166" fill="#94a3b8" font-family="ui-sans-serif, system-ui, sans-serif" font-size="12">AFTER (STRESSED VERIFICATION)</text>
  <text x="24" y="188" fill="#22c55e" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="15" font-weight="700">{after_str}</text>
</svg>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use flake_core::StressSummary;

    #[test]
    fn generates_valid_markdown_and_svg() {
        let state = WorkspaceState {
            baseline: None,
            reproduced: Some(StressSummary::from_counts(
                "node --test a.mjs".into(),
                "node --test".into(),
                4,
                20,
                900,
                Some(320),
                None,
                None,
            )),
            verified: Some(StressSummary::from_counts(
                "node --test a.mjs".into(),
                "node --test".into(),
                100,
                0,
                2400,
                None,
                None,
                None,
            )),
            gate_passed: Some(true),
            gate_notes: vec![],
        };
        let md = render_markdown(&state);
        assert!(md.contains("100/100 passed"));
        let svg = render_svg(&state);
        assert!(svg.starts_with("<svg"));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains("AST GATE PASSED"));
    }
}
