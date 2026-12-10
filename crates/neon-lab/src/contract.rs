//! The frozen experiment contract (`contract/experiment.toml`).
//! Read-only: nothing in neon-lab ever writes this file.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::paths;

pub const SEED: u64 = 1234;

#[derive(Debug, Deserialize)]
pub struct Contract {
    pub schema_version: String,
    pub git_rev: String,
    pub seed: u64,
    #[serde(default)]
    pub tools: BTreeMap<String, String>,
}

pub fn load(root: &Path) -> Result<Contract> {
    let path = root.join(paths::CONTRACT);
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

/// sha256 of the contract file's bytes: what every metrics record pins as `contract_sha256`.
pub fn sha256(root: &Path) -> Result<String> {
    let path = root.join(paths::CONTRACT);
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    Ok(hex(&Sha256::digest(bytes)))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Check the contract's own fields. Each mismatch is `<field>: <what is wrong>`.
pub fn verify(c: &Contract) -> Vec<String> {
    let mut bad = Vec::new();
    if !is_hex(&c.git_rev, 40) {
        bad.push(format!(
            "git_rev: expected 40 lowercase hex chars, got {:?}",
            c.git_rev
        ));
    }
    if c.seed != SEED {
        bad.push(format!("seed: expected {SEED}, got {}", c.seed));
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture(git_rev: &str, seed: u64) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("contract")).unwrap();
        let toml = format!("schema_version = \"1.0.0\"\ngit_rev = \"{git_rev}\"\nseed = {seed}\n");
        fs::write(dir.path().join(paths::CONTRACT), toml).unwrap();
        dir
    }

    fn mismatches(dir: &tempfile::TempDir) -> Vec<String> {
        verify(&load(dir.path()).unwrap())
    }

    const REV: &str = "7ae557604adf67be50417f59c2c2f167def9a775";

    #[test]
    fn intact_contract_verifies() {
        assert!(mismatches(&fixture(REV, 1234)).is_empty());
    }

    #[test]
    fn bad_git_rev_and_seed_are_named() {
        let m = mismatches(&fixture("main", 7));
        for field in ["git_rev:", "seed:"] {
            assert!(
                m.iter().any(|x| x.starts_with(field)),
                "{field} missing in {m:?}"
            );
        }
    }

    #[test]
    fn contract_sha256_changes_when_file_changes() {
        let dir = fixture(REV, 1234);
        let before = sha256(dir.path()).unwrap();
        let p = dir.path().join(paths::CONTRACT);
        fs::write(&p, fs::read_to_string(&p).unwrap() + "\n").unwrap();
        assert_ne!(before, sha256(dir.path()).unwrap());
    }

    #[test]
    fn committed_contract_verifies() {
        let root = crate::schema::tests::repo_root();
        let c = load(root).unwrap();
        assert_eq!(c.schema_version, crate::schema::SCHEMA_VERSION);
        assert!(verify(&c).is_empty());
    }
}
