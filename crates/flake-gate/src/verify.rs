use crate::fingerprint::{fingerprint_source, AstFingerprint};
use crate::snapshot::load_manifest;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateViolation {
    pub file: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateVerdict {
    pub passed: bool,
    pub override_used: bool,
    pub files_checked: usize,
    pub violations: Vec<GateViolation>,
    pub notes: Vec<String>,
}

pub fn compare_fingerprints(
    file: &str,
    pre: &AstFingerprint,
    post: &AstFingerprint,
) -> (Vec<GateViolation>, Vec<String>) {
    let mut violations = Vec::new();
    let mut notes = Vec::new();

    if post.assertion_count < pre.assertion_count {
        violations.push(GateViolation {
            file: file.to_string(),
            reason: format!(
                "assertion count dropped ({} -> {})",
                pre.assertion_count, post.assertion_count
            ),
        });
    }
    if post.weak_assertion_count > pre.weak_assertion_count {
        violations.push(GateViolation {
            file: file.to_string(),
            reason: format!(
                "weakened assertion matcher added ({} -> {})",
                pre.weak_assertion_count, post.weak_assertion_count
            ),
        });
    }
    if post.trivial_assertion_count > pre.trivial_assertion_count {
        violations.push(GateViolation {
            file: file.to_string(),
            reason: format!(
                "trivial literal assertion added ({} -> {})",
                pre.trivial_assertion_count, post.trivial_assertion_count
            ),
        });
    }
    if post.sleep_count > pre.sleep_count {
        violations.push(GateViolation {
            file: file.to_string(),
            reason: format!(
                "new sleep/delay call added ({} -> {})",
                pre.sleep_count, post.sleep_count
            ),
        });
    }
    if post.skip_retry_count > pre.skip_retry_count {
        violations.push(GateViolation {
            file: file.to_string(),
            reason: format!(
                "new skip/ignore/retry marker added ({} -> {})",
                pre.skip_retry_count, post.skip_retry_count
            ),
        });
    }
    if post.polling_helper_count > pre.polling_helper_count && violations.is_empty() {
        notes.push(format!(
            "{}: legitimate polling helper added ({} -> {}) with assertions preserved",
            file, pre.polling_helper_count, post.polling_helper_count
        ));
    }

    (violations, notes)
}

pub fn verify_snapshots(root: &Path, allow_refactor: bool) -> Result<GateVerdict> {
    let manifest = load_manifest(root)?;
    let mut all_violations = Vec::new();
    let mut all_notes = Vec::new();

    for entry in &manifest.files {
        let target = root.join(&entry.rel_path);
        let src = fs::read_to_string(&target)
            .with_context(|| format!("failed to read {}", target.display()))?;
        let post_fp = fingerprint_source(entry.language, &src)?;
        let (v, n) = compare_fingerprints(&entry.rel_path, &entry.fingerprint, &post_fp);
        all_violations.extend(v);
        all_notes.extend(n);
    }

    let passed = if all_violations.is_empty() {
        true
    } else if allow_refactor {
        all_notes.push(format!(
            "--allow-refactor override used; {} AST warning(s) recorded",
            all_violations.len()
        ));
        true
    } else {
        false
    };

    Ok(GateVerdict {
        passed,
        override_used: allow_refactor && !all_violations.is_empty(),
        files_checked: manifest.files.len(),
        violations: all_violations,
        notes: all_notes,
    })
}
