use crate::fingerprint::{fingerprint_source, AstFingerprint, LanguageKind};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSnapshot {
    pub rel_path: String,
    pub sha256: String,
    pub language: LanguageKind,
    pub fingerprint: AstFingerprint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
    pub files: Vec<FileSnapshot>,
}

fn snapshots_dir(root: &Path) -> PathBuf {
    root.join(".flake-anything").join("snapshots")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn create_snapshot(root: &Path, paths: &[PathBuf]) -> Result<SnapshotManifest> {
    if paths.is_empty() {
        bail!("no test file paths provided to snapshot");
    }
    let snap_dir = snapshots_dir(root);
    let files_dir = snap_dir.join("files");
    fs::create_dir_all(&files_dir)?;

    let mut entries = Vec::new();
    for raw_path in paths {
        let abs = if raw_path.is_absolute() {
            raw_path.clone()
        } else {
            root.join(raw_path)
        };
        let lang = LanguageKind::from_path(&abs)
            .with_context(|| format!("unsupported test file extension: {}", abs.display()))?;
        let bytes = fs::read(&abs).with_context(|| format!("failed to read {}", abs.display()))?;
        let text = std::str::from_utf8(&bytes)
            .with_context(|| format!("file is not valid UTF-8: {}", abs.display()))?;
        let fp = fingerprint_source(lang, text)?;
        let hash = sha256_hex(&bytes);

        fs::write(files_dir.join(&hash), &bytes)?;

        let rel = abs
            .strip_prefix(root)
            .unwrap_or(&abs)
            .to_string_lossy()
            .replace('\\', "/");

        entries.push(FileSnapshot {
            rel_path: rel,
            sha256: hash,
            language: lang,
            fingerprint: fp,
        });
    }

    let manifest = SnapshotManifest { files: entries };
    fs::write(snap_dir.join("manifest.json"), serde_json::to_string_pretty(&manifest)?)?;
    Ok(manifest)
}

pub fn load_manifest(root: &Path) -> Result<SnapshotManifest> {
    let p = snapshots_dir(root).join("manifest.json");
    let raw = fs::read_to_string(&p)
        .with_context(|| format!("no snapshot manifest found at {}; run `flake-anything snapshot` first", p.display()))?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn restore_snapshot(root: &Path) -> Result<Vec<PathBuf>> {
    let manifest = load_manifest(root)?;
    let files_dir = snapshots_dir(root).join("files");
    let mut restored = Vec::new();

    for entry in &manifest.files {
        let backup = files_dir.join(&entry.sha256);
        let bytes = fs::read(&backup)
            .with_context(|| format!("missing backup blob for {}", entry.rel_path))?;
        let target = root.join(&entry.rel_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, bytes)?;
        restored.push(target);
    }
    Ok(restored)
}
