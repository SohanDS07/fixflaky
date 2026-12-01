use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressSummary {
    pub command: String,
    pub runner: String,
    pub total_runs: usize,
    pub passed: usize,
    pub failed: usize,
    pub elapsed_ms: u64,
    pub first_repro_ms: Option<u64>,
    pub fail_rate: f64,
    pub detection_prob_100: f64,
    pub upper_bound_95: f64,
    pub stopped_early_reason: Option<String>,
    pub sample_failure_output: Option<String>,
}

impl StressSummary {
    pub fn from_counts(
        command: String,
        runner: String,
        passed: usize,
        failed: usize,
        elapsed_ms: u64,
        first_repro_ms: Option<u64>,
        stopped_early_reason: Option<String>,
        sample_failure_output: Option<String>,
    ) -> Self {
        let total_runs = passed + failed;
        let p = if total_runs == 0 {
            0.0
        } else {
            failed as f64 / total_runs as f64
        };
        let detection_prob_100 = detection_prob(p, 100);
        let upper_bound_95 = upper_confidence_bound_95(total_runs, failed);

        Self {
            command,
            runner,
            total_runs,
            passed,
            failed,
            elapsed_ms,
            first_repro_ms,
            fail_rate: p,
            detection_prob_100,
            upper_bound_95,
            stopped_early_reason,
            sample_failure_output,
        }
    }
}

/// Probability of observing at least one failure in `n` runs given per-run fail rate `p`:
/// 1 - (1 - p)^n
pub fn detection_prob(p: f64, n: usize) -> f64 {
    if p <= 0.0 || n == 0 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    1.0 - (1.0 - p).powi(n as i32)
}

/// 95% upper confidence bound on the true failure rate when `failed == 0` over `n` runs:
/// 1 - 0.05^(1/n). If `failed > 0`, returns the observed failure rate + Wilson half-width clamped to 1.0.
pub fn upper_confidence_bound_95(n: usize, failed: usize) -> f64 {
    if n == 0 {
        return 1.0;
    }
    if failed == 0 {
        return 1.0 - 0.05_f64.powf(1.0 / n as f64);
    }
    let z = 1.96_f64;
    let nf = n as f64;
    let p = failed as f64 / nf;
    let denom = 1.0 + z * z / nf;
    let center = p + z * z / (2.0 * nf);
    let margin = z * ((p * (1.0 - p) + z * z / (4.0 * nf)) / nf).sqrt();
    ((center + margin) / denom).min(1.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprtDecision {
    Continue,
    AcceptStable,
    RejectFlaky,
}

/// Sequential Probability Ratio Test (SPRT) for adaptive early-stopping on slow E2E suites.
/// H0: p <= p0 (e.g. 0.005), H1: p >= p1 (e.g. 0.10).
pub fn sprt_decision(passed: usize, failed: usize, p0: f64, p1: f64) -> SprtDecision {
    if passed + failed < 10 {
        return SprtDecision::Continue;
    }
    let alpha = 0.05_f64;
    let beta = 0.05_f64;
    let upper = ((1.0 - beta) / alpha).ln();
    let lower = (beta / (1.0 - alpha)).ln();

    let llr = (failed as f64) * (p1 / p0).ln() + (passed as f64) * ((1.0 - p1) / (1.0 - p0)).ln();
    if llr >= upper {
        SprtDecision::RejectFlaky
    } else if llr <= lower {
        SprtDecision::AcceptStable
    } else {
        SprtDecision::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_matches_binomial_expectations() {
        let ucb_100 = upper_confidence_bound_95(100, 0);
        assert!((ucb_100 - 0.029513).abs() < 1e-4);

        let det = detection_prob(0.10, 100);
        assert!(det > 0.9999);

        assert_eq!(sprt_decision(5, 0, 0.005, 0.10), SprtDecision::Continue);
        assert_eq!(sprt_decision(0, 10, 0.005, 0.10), SprtDecision::RejectFlaky);
    }
}
