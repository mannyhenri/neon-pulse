//! PUL-04 reference: the gate. For each of PUL-01 and PUL-02, the latest record (max run_id) must
//! exist, match the metrics schema, have status "pass", and carry the current contract_sha256.

use std::fs;
use std::path::Path;

use anyhow::Result;
use serde_json::Value;

use super::{Ctx, Epic, Outcome};
use crate::record::{self, Metric};
use crate::{paths, schema};

pub fn run(ctx: &Ctx) -> Result<Outcome> {
    let mut outcome = Outcome::default();
    let mut failing = Vec::new();
    for epic in Epic::MEASURED {
        let key = epic.slug().replace('-', "_");
        let ok = match check(ctx.root, epic, ctx.contract_sha256) {
            Ok(run_id) => {
                outcome.extra.insert(format!("{key}_run_id"), run_id);
                true
            }
            Err(reason) => {
                outcome.failures.push(format!("{}: {reason}", epic.id()));
                failing.push(epic.id());
                false
            }
        };
        outcome.metrics.push(Metric::new(
            &format!("{key}_ok"),
            f64::from(u8::from(ok)),
            "bool",
        ));
    }
    if !failing.is_empty() {
        outcome
            .extra
            .insert("failing_epics".into(), failing.join(","));
    }
    Ok(outcome)
}

/// The latest record's run_id if it passes the gate, else why not.
fn check(root: &Path, epic: Epic, contract_sha256: &str) -> Result<String, String> {
    let dir = root.join(paths::METRICS_DIR).join(epic.id());
    let latest = fs::read_dir(&dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|x| x == "json")
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(record::is_run_id)
        })
        .max()
        .ok_or_else(|| format!("no records in {}", dir.display()))?;
    let name = latest.display();

    let text = fs::read_to_string(&latest).map_err(|e| format!("cannot read {name}: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{name} is not JSON: {e}"))?;
    let errors = schema::check(root, schema::Kind::Metrics, &v).map_err(|e| format!("{e:#}"))?;
    if !errors.is_empty() {
        return Err(format!(
            "{name} does not match the schema: {}",
            errors.join("; ")
        ));
    }
    // A record only counts for the epic and run it names, so a copied file cannot stand in.
    let stem = latest
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if v["epic"] != epic.id() || v["run_id"] != stem {
        return Err(format!(
            "{name} is not a {} record of that run (epic {}, run_id {})",
            epic.id(),
            v["epic"],
            v["run_id"]
        ));
    }
    if v["status"] != "pass" {
        return Err(format!("latest run {name} has status {}", v["status"]));
    }
    if v["contract_sha256"] != contract_sha256 {
        return Err(format!(
            "latest run {name} was made under contract {} (current {contract_sha256})",
            v["contract_sha256"]
        ));
    }
    Ok(v["run_id"].as_str().unwrap_or_default().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::tests::{root_with_metrics_schema, valid_record};

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn put(dir: &Path, epic: Epic, run_id: &str, edit: impl FnOnce(&mut Value)) {
        let mut v = valid_record();
        v["epic"] = epic.id().into();
        v["run_id"] = run_id.into();
        v["contract_sha256"] = SHA.into();
        edit(&mut v);
        let d = dir.join(paths::METRICS_DIR).join(epic.id());
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(format!("{run_id}.json")), v.to_string()).unwrap();
    }

    fn all_pass(dir: &Path) {
        for (i, e) in Epic::MEASURED.into_iter().enumerate() {
            put(
                dir,
                e,
                &format!("20261130T00000000000000{i}Z-{}", e.slug()),
                |_| {},
            );
        }
    }

    #[test]
    fn passes_when_latest_records_are_valid_and_current() {
        let dir = root_with_metrics_schema();
        all_pass(dir.path());
        for e in Epic::MEASURED {
            assert!(check(dir.path(), e, SHA).is_ok(), "{e:?}");
        }
    }

    #[test]
    fn missing_epic_fails() {
        let dir = root_with_metrics_schema();
        all_pass(dir.path());
        fs::remove_dir_all(dir.path().join("results/metrics/PUL-02")).unwrap();
        assert!(check(dir.path(), Epic::Pul02, SHA)
            .unwrap_err()
            .contains("no records"));
    }

    #[test]
    fn only_the_latest_record_counts() {
        let dir = root_with_metrics_schema();
        all_pass(dir.path());
        put(
            dir.path(),
            Epic::Pul01,
            "20261201T000000000000000Z-pul-01",
            |v| v["status"] = "fail".into(),
        );
        assert!(check(dir.path(), Epic::Pul01, SHA)
            .unwrap_err()
            .contains("status"));
    }

    #[test]
    fn stray_json_files_are_not_runs() {
        let dir = root_with_metrics_schema();
        all_pass(dir.path());
        fs::write(dir.path().join("results/metrics/PUL-01/notes.json"), "{}").unwrap();
        assert!(check(dir.path(), Epic::Pul01, SHA).is_ok());
    }

    /// For every measured epic, a record naming another epic, or another run, never counts.
    #[test]
    fn records_must_name_their_own_epic_and_run() {
        for epic in Epic::MEASURED {
            let latest = format!("20261201T000000000000000Z-{}", epic.slug());
            let other = Epic::MEASURED.into_iter().find(|e| *e != epic).unwrap();

            let dir = root_with_metrics_schema();
            all_pass(dir.path());
            put(dir.path(), epic, &latest, |v| v["epic"] = other.id().into());
            let err = check(dir.path(), epic, SHA).unwrap_err();
            assert!(
                err.contains(&format!("not a {} record", epic.id())),
                "{epic:?}: {err}"
            );

            let dir = root_with_metrics_schema();
            all_pass(dir.path());
            put(dir.path(), epic, &latest, |v| {
                v["run_id"] = format!("20261130T000000000000009Z-{}", epic.slug()).into()
            });
            let err = check(dir.path(), epic, SHA).unwrap_err();
            assert!(
                err.contains(&format!("not a {} record", epic.id())),
                "{epic:?}: {err}"
            );
        }
    }

    #[test]
    fn stale_contract_fails() {
        let dir = root_with_metrics_schema();
        all_pass(dir.path());
        assert!(check(dir.path(), Epic::Pul01, &"0".repeat(64))
            .unwrap_err()
            .contains("contract"));
    }

    #[test]
    fn invalid_record_fails() {
        let dir = root_with_metrics_schema();
        all_pass(dir.path());
        put(
            dir.path(),
            Epic::Pul02,
            "20261201T000000000000000Z-pul-02",
            |v| v["metrics"] = serde_json::json!([]),
        );
        assert!(check(dir.path(), Epic::Pul02, SHA)
            .unwrap_err()
            .contains("schema"));
    }
}
