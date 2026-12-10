//! `neon-lab baseline <epic>`: verify the contract, run the epic body, write a schema-valid
//! record (pass or fail) and its CSV rows.

mod pul01;
mod pul02;
mod pul04;

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use clap::ValueEnum;

use crate::contract::{self, Contract};
use crate::record::{self, Metric, Record};
use crate::{host, schema};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Epic {
    #[value(name = "pul-01")]
    Pul01,
    #[value(name = "pul-02")]
    Pul02,
    #[value(name = "pul-04")]
    Pul04,
}

impl Epic {
    pub const MEASURED: [Epic; 2] = [Epic::Pul01, Epic::Pul02];

    pub fn id(self) -> &'static str {
        match self {
            Epic::Pul01 => "PUL-01",
            Epic::Pul02 => "PUL-02",
            Epic::Pul04 => "PUL-04",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Epic::Pul01 => "pul-01",
            Epic::Pul02 => "pul-02",
            Epic::Pul04 => "pul-04",
        }
    }
}

/// What an epic body produces. `failures` non-empty means status "fail".
#[derive(Default)]
pub struct Outcome {
    pub metrics: Vec<Metric>,
    pub extra: BTreeMap<String, String>,
    pub failures: Vec<String>,
}

pub struct Ctx<'a> {
    pub root: &'a Path,
    pub contract: &'a Contract,
    pub contract_sha256: &'a str,
    pub run_id: &'a str,
}

/// Run one baseline. Returns true when the record's status is "pass".
pub fn run(root: &Path, epic: Epic) -> Result<bool> {
    let (started, run_id) = record::fresh_run_id(root, epic.id(), epic.slug());
    // A contract that cannot be read is a failed run, and failed runs are recorded too.
    let loaded = contract::sha256(root).and_then(|sha| Ok((sha, contract::load(root)?)));
    let outcome = match &loaded {
        Err(e) => failed(format!("contract unreadable: {e:#}")),
        Ok((contract_sha256, contract)) => match contract::verify(contract) {
            mismatches if !mismatches.is_empty() => {
                failed(format!("contract verify failed: {}", mismatches.join("; ")))
            }
            _ => {
                let ctx = Ctx {
                    root,
                    contract,
                    contract_sha256,
                    run_id: &run_id,
                };
                let body = match epic {
                    Epic::Pul01 => pul01::run(&ctx),
                    Epic::Pul02 => pul02::run(&ctx),
                    Epic::Pul04 => pul04::run(&ctx),
                };
                body.unwrap_or_else(|e| failed(format!("{e:#}")))
            }
        },
    };
    // Without a readable contract there is no real hash; all zeros never matches a contract,
    // so the PUL-04 gate can never count such a record.
    let (contract_sha256, schema_version) = match &loaded {
        Ok((sha, c)) => (sha.clone(), c.schema_version.clone()),
        Err(_) => ("0".repeat(64), schema::SCHEMA_VERSION.to_string()),
    };

    let pass = outcome.failures.is_empty();
    let mut extra = outcome.extra;
    if !pass {
        extra.insert("error".into(), redact(&outcome.failures.join("; ")));
    }
    let rec = Record {
        schema_version,
        epic: epic.id().into(),
        run_id,
        host: host::hostname(),
        git_rev: host::git_rev(root),
        contract_sha256,
        started_at: record::rfc3339(started),
        status: if pass { "pass" } else { "fail" }.into(),
        metrics: outcome.metrics,
        extra,
    };
    // Refuse before writing anything if the CSV cannot take the rows (keeps JSON and CSV in step).
    record::csv_has_header(root)?;
    let path = record::write(root, &rec)?;
    record::append_csv(root, &rec)?;

    println!("{} {} -> {}", rec.epic, rec.status, path.display());
    for m in &rec.metrics {
        println!("  {} = {} {}", m.name, m.value, m.unit);
    }
    for f in &outcome.failures {
        eprintln!("FAIL {f}");
    }
    Ok(pass)
}

/// A failed run still needs one metric to be schema-valid.
fn failed(reason: String) -> Outcome {
    Outcome {
        metrics: vec![Metric::new("run_failed", 1.0, "bool")],
        failures: vec![reason],
        ..Outcome::default()
    }
}

/// Failure text lands in committed records: hide the local home path.
fn redact(text: &str) -> String {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok();
    redact_with(text, home.as_deref())
}

fn redact_with(text: &str, home: Option<&str>) -> String {
    match home {
        Some(h) if h.len() > 1 => text.replace(h, "~"),
        _ => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::tests::root_with_metrics_schema;
    use std::fs;

    /// A root with the metrics schema and `toml` as the contract.
    fn root_with_contract(toml: Option<&str>) -> tempfile::TempDir {
        let dir = root_with_metrics_schema();
        if let Some(toml) = toml {
            fs::create_dir_all(dir.path().join("contract")).unwrap();
            fs::write(dir.path().join(crate::paths::CONTRACT), toml).unwrap();
        }
        dir
    }

    const VALID: &str = "schema_version = \"1.0.0\"\n\
        git_rev = \"7ae557604adf67be50417f59c2c2f167def9a775\"\nseed = 1234\n";

    /// Every way a run can fail before its body produces numbers must still leave exactly one
    /// schema-valid `fail` record and its CSV rows.
    #[test]
    fn every_pre_record_failure_path_writes_one_fail_record() {
        let missing_seed = VALID.replace("seed = 1234\n", "");
        let wrong_seed = VALID.replace("1234", "7");
        let cases: [(&str, Option<&str>, Epic, &str); 5] = [
            (
                "contract file missing",
                None,
                Epic::Pul02,
                "contract unreadable",
            ),
            (
                "contract is not TOML",
                Some("not = [toml"),
                Epic::Pul02,
                "contract unreadable",
            ),
            (
                "required field missing",
                Some(&missing_seed),
                Epic::Pul01,
                "contract unreadable",
            ),
            ("seed changed", Some(&wrong_seed), Epic::Pul02, "seed:"),
            (
                "epic body fails",
                Some(VALID),
                Epic::Pul04,
                "PUL-01: no records",
            ),
        ];
        for (case, toml, epic, reason) in cases {
            let dir = root_with_contract(toml);
            assert!(!run(dir.path(), epic).unwrap(), "{case}: run should fail");

            let recs: Vec<_> = fs::read_dir(dir.path().join("results/metrics").join(epic.id()))
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            assert_eq!(recs.len(), 1, "{case}: exactly one record");
            let v: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&recs[0]).unwrap()).unwrap();
            let errors =
                crate::schema::check(dir.path(), crate::schema::Kind::Metrics, &v).unwrap();
            assert!(errors.is_empty(), "{case}: schema errors {errors:?}");
            assert_eq!(v["status"], "fail", "{case}");
            let error = v["extra"]["error"].as_str().unwrap_or_default();
            assert!(
                error.contains(reason),
                "{case}: error {error:?} lacks {reason:?}"
            );

            let csv = fs::read_to_string(dir.path().join(crate::paths::METRICS_CSV)).unwrap();
            let rows: Vec<&str> = csv.lines().skip(1).collect();
            assert_eq!(
                rows.len(),
                v["metrics"].as_array().unwrap().len(),
                "{case}: csv rows"
            );
            assert!(
                rows.iter()
                    .all(|r| r.starts_with(v["run_id"].as_str().unwrap())),
                "{case}"
            );
        }
    }

    #[test]
    fn bad_csv_header_writes_no_json_record() {
        let dir = root_with_metrics_schema();
        let csv = dir.path().join(crate::paths::METRICS_CSV);
        fs::create_dir_all(csv.parent().unwrap()).unwrap();
        fs::write(&csv, "a,b,c\n").unwrap();
        assert!(run(dir.path(), Epic::Pul02).is_err());
        assert!(!dir.path().join("results/metrics/PUL-02").exists());
        assert_eq!(fs::read_to_string(&csv).unwrap(), "a,b,c\n");
    }

    #[test]
    fn redact_hides_the_home_path() {
        assert_eq!(redact_with("no path here", None), "no path here");
        assert_eq!(
            redact_with("No such file: /Users/someone/x.py", Some("/Users/someone")),
            "No such file: ~/x.py"
        );
    }
}
