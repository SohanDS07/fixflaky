use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerKind {
    Vitest,
    Jest,
    NodeTest,
    Pytest,
    CargoTest,
    GoTest,
    Playwright,
    Generic,
}

impl RunnerKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunnerKind::Vitest => "vitest",
            RunnerKind::Jest => "jest",
            RunnerKind::NodeTest => "node --test",
            RunnerKind::Pytest => "pytest",
            RunnerKind::CargoTest => "cargo test",
            RunnerKind::GoTest => "go test",
            RunnerKind::Playwright => "playwright",
            RunnerKind::Generic => "generic",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestCommand {
    pub runner: RunnerKind,
    pub program: String,
    pub args: Vec<String>,
}

impl TestCommand {
    /// Auto-detects the test runner from a raw command slice (e.g. `["npx", "vitest", "run", "foo.test.ts"]`).
    pub fn parse(raw: &[String]) -> Option<Self> {
        if raw.is_empty() {
            return None;
        }
        let joined = raw.join(" ").to_lowercase();
        let first = raw[0].to_lowercase();

        let runner = if joined.contains("vitest") {
            RunnerKind::Vitest
        } else if joined.contains("playwright") {
            RunnerKind::Playwright
        } else if joined.contains("jest") {
            RunnerKind::Jest
        } else if (first == "node" || first.ends_with("\\node.exe") || first.ends_with("/node"))
            && raw.iter().any(|a| a == "--test")
        {
            RunnerKind::NodeTest
        } else if joined.contains("pytest") {
            RunnerKind::Pytest
        } else if (first == "cargo" || first.ends_with("\\cargo.exe"))
            && raw.get(1).map(|s| s == "test").unwrap_or(false)
        {
            RunnerKind::CargoTest
        } else if (first == "go" || first.ends_with("\\go.exe"))
            && raw.get(1).map(|s| s == "test").unwrap_or(false)
        {
            RunnerKind::GoTest
        } else {
            RunnerKind::Generic
        };

        Some(Self {
            runner,
            program: raw[0].clone(),
            args: raw[1..].to_vec(),
        })
    }

    pub fn display_cmd(&self) -> String {
        if self.args.is_empty() {
            self.program.clone()
        } else {
            format!("{} {}", self.program, self.args.join(" "))
        }
    }

    /// Translates runner flags for stress/shuffle execution without breaking vanilla runners.
    pub fn build_iteration_args(&self, shuffle: bool, seed: u64) -> Vec<String> {
        let mut out = self.args.clone();
        if !shuffle {
            return out;
        }
        match self.runner {
            RunnerKind::Vitest => {
                if !out.iter().any(|a| a.contains("sequence.shuffle")) {
                    out.push("--sequence.shuffle".to_string());
                    out.push(format!("--sequence.seed={seed}"));
                }
            }
            RunnerKind::Jest => {
                if !out.iter().any(|a| a == "--randomize") {
                    out.push("--randomize".to_string());
                    out.push(format!("--seed={seed}"));
                }
            }
            RunnerKind::GoTest => {
                if !out.iter().any(|a| a.starts_with("-shuffle")) {
                    out.push("-shuffle=on".to_string());
                }
                if !out.iter().any(|a| a.starts_with("-count")) {
                    out.push("-count=1".to_string());
                }
            }
            RunnerKind::NodeTest
            | RunnerKind::Pytest
            | RunnerKind::CargoTest
            | RunnerKind::Playwright
            | RunnerKind::Generic => {}
        }
        out
    }

    /// Generates deterministic-per-run environment jitter (TZ, locale, hash seed, jitter seed).
    pub fn iteration_env(seed: u64, run_idx: usize, enable_jitter: bool) -> HashMap<String, String> {
        let mut env = HashMap::new();
        if !enable_jitter {
            return env;
        }
        const TIMEZONES: [&str; 3] = ["UTC", "America/Los_Angeles", "Asia/Tokyo"];
        const LOCALES: [&str; 2] = ["C.UTF-8", "en_US.UTF-8"];
        env.insert("TZ".to_string(), TIMEZONES[run_idx % TIMEZONES.len()].to_string());
        env.insert("LC_ALL".to_string(), LOCALES[run_idx % LOCALES.len()].to_string());
        env.insert("PYTHONHASHSEED".to_string(), ((seed % 4_294_967_295) + 1).to_string());
        env.insert("FLAKE_JITTER_SEED".to_string(), seed.to_string());
        env
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_runners_accurately() {
        let v = TestCommand::parse(&["npx".into(), "vitest".into(), "run".into(), "a.test.ts".into()]).unwrap();
        assert_eq!(v.runner, RunnerKind::Vitest);
        assert!(v.build_iteration_args(true, 42).contains(&"--sequence.shuffle".to_string()));

        let g = TestCommand::parse(&["go".into(), "test".into(), "./...".into()]).unwrap();
        assert_eq!(g.runner, RunnerKind::GoTest);
        assert!(g.build_iteration_args(true, 42).contains(&"-shuffle=on".to_string()));

        let p = TestCommand::parse(&["python".into(), "-m".into(), "pytest".into(), "t.py".into()]).unwrap();
        assert_eq!(p.runner, RunnerKind::Pytest);

        let n = TestCommand::parse(&["node".into(), "--test".into(), "race.mjs".into()]).unwrap();
        assert_eq!(n.runner, RunnerKind::NodeTest);

        let c = TestCommand::parse(&["cargo".into(), "test".into(), "my_test".into()]).unwrap();
        assert_eq!(c.runner, RunnerKind::CargoTest);

        let pw = TestCommand::parse(&["npx".into(), "playwright".into(), "test".into()]).unwrap();
        assert_eq!(pw.runner, RunnerKind::Playwright);
    }
}
