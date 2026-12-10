//! Validation against the hand-written JSON Schemas in `schema/` (the source of truth).

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::paths;

/// Version of the record and manifest formats in `schema/`; the contract pins the same value.
pub const SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Manifest,
    Metrics,
}

impl Kind {
    /// A manifest always carries `hostname`; anything else is treated as a metrics record,
    /// so a record that lost its `epic` still reports the missing `epic`.
    pub fn of(v: &Value) -> Kind {
        if v.get("hostname").is_some() {
            Kind::Manifest
        } else {
            Kind::Metrics
        }
    }

    fn schema_path(self) -> &'static str {
        match self {
            Kind::Manifest => paths::MANIFEST_SCHEMA,
            Kind::Metrics => paths::METRICS_SCHEMA,
        }
    }
}

/// Validate `v`; `Ok(errors)` is empty when valid. Each error reads `<json pointer>: <message>`.
pub fn check(root: &Path, kind: Kind, v: &Value) -> Result<Vec<String>> {
    let path = root.join(kind.schema_path());
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let schema: Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    let validator = jsonschema::validator_for(&schema)
        .map_err(|e| anyhow::anyhow!("compiling {}: {e}", path.display()))?;
    Ok(validator
        .iter_errors(v)
        .map(|e| {
            let pointer = e.instance_path.to_string();
            let pointer = if pointer.is_empty() {
                "/".to_string()
            } else {
                pointer
            };
            format!("{pointer}: {e}")
        })
        .collect())
}

/// `neon-lab validate <file>`: returns the errors for the file (empty when valid).
pub fn validate_file(root: &Path, file: &Path) -> Result<Vec<String>> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let v: Value = serde_json::from_str(&text)
        .with_context(|| format!("{} is not valid JSON", file.display()))?;
    check(root, Kind::of(&v), &v)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub fn repo_root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    /// A temp root holding only `schema/metrics.schema.json`.
    pub fn root_with_metrics_schema() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("schema")).unwrap();
        std::fs::copy(
            repo_root().join(paths::METRICS_SCHEMA),
            dir.path().join(paths::METRICS_SCHEMA),
        )
        .unwrap();
        dir
    }

    pub fn valid_record() -> Value {
        json!({
            "schema_version": "1.0.0",
            "epic": "PUL-02",
            "run_id": "20261130T142233123456789Z-pul-02",
            "host": "Mannys-Mac-Pro.local",
            "git_rev": "0123456789abcdef0123456789abcdef01234567",
            "contract_sha256": "a".repeat(64),
            "started_at": "2026-11-30T14:22:33.123Z",
            "status": "pass",
            "metrics": [{"name": "raw_bytes", "value": 4194304, "unit": "B"}]
        })
    }

    fn errors(v: &Value) -> Vec<String> {
        check(repo_root(), Kind::Metrics, v).unwrap()
    }

    #[test]
    fn accepts_valid_record() {
        assert!(errors(&valid_record()).is_empty());
    }

    #[test]
    fn rejects_unknown_epic_with_path() {
        let mut v = valid_record();
        v["epic"] = json!("PUL-09");
        let e = errors(&v);
        assert!(e.iter().any(|m| m.starts_with("/epic:")), "{e:?}");
    }

    #[test]
    fn rejects_missing_epic_naming_it() {
        let mut v = valid_record();
        v.as_object_mut().unwrap().remove("epic");
        assert_eq!(Kind::of(&v), Kind::Metrics);
        let e = errors(&v);
        assert!(e.iter().any(|m| m.contains("\"epic\"")), "{e:?}");
    }

    #[test]
    fn rejects_string_metric_value_with_path() {
        let mut v = valid_record();
        v["metrics"][0]["value"] = json!("fast");
        let e = errors(&v);
        assert!(
            e.iter().any(|m| m.starts_with("/metrics/0/value:")),
            "{e:?}"
        );
    }

    #[test]
    fn accepts_null_git_rev_and_extra_strings() {
        let mut v = valid_record();
        v["git_rev"] = Value::Null;
        v["extra"] = json!({"payload_sha256": "b".repeat(64)});
        assert!(errors(&v).is_empty());
    }

    #[test]
    fn manifest_unreachable_peer_shape_is_valid() {
        let v = json!({
            "schema_version": "1.0.0", "hostname": "h", "role": null,
            "os": {"name": "macos", "version": "15.0", "kernel": "24.0.0", "arch": "x86_64"},
            "cpu": {"model": "Xeon", "cores": 56}, "ram_bytes": 1,
            "tool_versions": {"rustc": "rustc 1.94.0", "cargo": null, "iperf3": "iperf 3.22.1"},
            "network": {"loopback": {"iperf3_throughput_mbps": 1.5, "ping_rtt_ms": 0.05},
                        "peers": [{"host": "203.0.113.1", "status": "unreachable",
                                   "iperf3_throughput_mbps": null, "ping_rtt_ms": null}]},
            "gaps": [], "git_rev": null, "collected_at": "2026-11-30T14:22:33Z"
        });
        assert_eq!(Kind::of(&v), Kind::Manifest);
        assert!(check(repo_root(), Kind::Manifest, &v).unwrap().is_empty());
    }
}
