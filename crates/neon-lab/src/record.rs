//! Baseline run records: `results/metrics/<EPIC>/<run_id>.json` plus rows in `metrics.csv`.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

use crate::{paths, schema};

pub const CSV_HEADER: &str = "run_id,epic,host,git_rev,started_at,metric,value,unit";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Metric {
    pub name: String,
    pub value: f64,
    pub unit: String,
}

impl Metric {
    pub fn new(name: &str, value: f64, unit: &str) -> Metric {
        Metric {
            name: name.into(),
            value,
            unit: unit.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub schema_version: String,
    pub epic: String,
    pub run_id: String,
    pub host: String,
    pub git_rev: Option<String>,
    pub contract_sha256: String,
    pub started_at: String,
    pub status: String,
    pub metrics: Vec<Metric>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

/// Sortable, unique-per-nanosecond id: `20261130T142233123456789Z-pul-02`.
/// Lexicographic order is time order, which is how PUL-04 finds the latest run.
pub fn run_id(at: DateTime<Utc>, epic_slug: &str) -> String {
    format!("{}-{epic_slug}", at.format("%Y%m%dT%H%M%S%9fZ"))
}

pub fn rfc3339(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// A run_id whose record does not exist yet. `write` still refuses to overwrite as a last guard.
pub fn fresh_run_id(root: &Path, epic_id: &str, epic_slug: &str) -> (DateTime<Utc>, String) {
    let dir = root.join(paths::METRICS_DIR).join(epic_id);
    loop {
        let at = Utc::now();
        let id = run_id(at, epic_slug);
        if !dir.join(format!("{id}.json")).exists() {
            return (at, id);
        }
        std::thread::yield_now();
    }
}

/// True for names `run_id` produces: `YYYYMMDDTHHMMSS` + 9 fraction digits + `Z-pul-0[1-4]`.
pub fn is_run_id(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    b.len() == 32
        && digits(0..8)
        && b[8] == b'T'
        && digits(9..24)
        && s[24..31] == *"Z-pul-0"
        && (b'1'..=b'4').contains(&b[31])
}

/// Self-validate, then write the record with `create_new` (never overwrite a run).
pub fn write(root: &Path, rec: &Record) -> Result<PathBuf> {
    let value = serde_json::to_value(rec)?;
    let errors = schema::check(root, schema::Kind::Metrics, &value)?;
    if !errors.is_empty() {
        bail!(
            "internal error: record does not match the metrics schema: {}",
            errors.join("; ")
        );
    }
    let dir = root.join(paths::METRICS_DIR).join(&rec.epic);
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(format!("{}.json", rec.run_id));
    let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            bail!("run {} already exists", rec.run_id)
        }
        Err(e) => return Err(e).with_context(|| format!("creating {}", path.display())),
    };
    let mut text = serde_json::to_string_pretty(rec)?;
    text.push('\n');
    file.write_all(text.as_bytes())?;
    Ok(path)
}

/// Whether `metrics.csv` can take rows: true if it exists with the expected header, false if it
/// does not exist yet; an error if its header differs. Checked before a record is written so a
/// run never leaves a JSON record without its CSV rows.
pub fn csv_has_header(root: &Path) -> Result<bool> {
    let path = root.join(paths::METRICS_CSV);
    match fs::File::open(&path) {
        Ok(file) => {
            let mut first = String::new();
            BufReader::new(file).read_line(&mut first)?;
            let first = first.trim_end_matches(['\r', '\n']);
            if first != CSV_HEADER {
                bail!(
                    "{} has header {first:?}, expected {CSV_HEADER:?}; not appending",
                    path.display()
                );
            }
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Append one row per metric. Creates the file with the header; refuses a file whose header differs.
pub fn append_csv(root: &Path, rec: &Record) -> Result<()> {
    let path = root.join(paths::METRICS_CSV);
    let mut rows = csv::WriterBuilder::new()
        .has_headers(false)
        .from_writer(Vec::new());
    if !csv_has_header(root)? {
        fs::create_dir_all(path.parent().expect("csv path has a parent"))?;
        rows.write_record(CSV_HEADER.split(','))?;
    }
    let git_rev = rec.git_rev.clone().unwrap_or_default();
    for m in &rec.metrics {
        let value = m.value.to_string();
        rows.write_record([
            &rec.run_id,
            &rec.epic,
            &rec.host,
            &git_rev,
            &rec.started_at,
            &m.name,
            &value,
            &m.unit,
        ])?;
    }
    let bytes = rows
        .into_inner()
        .map_err(|e| anyhow::anyhow!("csv buffer: {e}"))?;
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?
        .write_all(&bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::tests::root_with_metrics_schema;

    fn sample(run_id: &str) -> Record {
        Record {
            schema_version: "1.0.0".into(),
            epic: "PUL-02".into(),
            run_id: run_id.into(),
            host: "h".into(),
            git_rev: None,
            contract_sha256: "c".repeat(64),
            started_at: "2026-11-30T14:22:33.123Z".into(),
            status: "pass".into(),
            metrics: vec![
                Metric::new("raw_bytes", 3670016.0, "B"),
                Metric::new("encode_ms", 1.5, "ms"),
            ],
            extra: BTreeMap::new(),
        }
    }

    #[test]
    fn run_ids_sort_in_time_order_and_match_schema_pattern() {
        let a = run_id("2026-11-30T14:22:33.000000001Z".parse().unwrap(), "pul-02");
        let b = run_id("2026-11-30T14:22:33.000000010Z".parse().unwrap(), "pul-02");
        let c = run_id("2026-12-01T00:00:00Z".parse().unwrap(), "pul-02");
        assert_eq!(a, "20261130T142233000000001Z-pul-02");
        assert!(a < b && b < c);
    }

    #[test]
    fn is_run_id_accepts_only_generated_names() {
        let id = run_id("2026-11-30T14:22:33.000000001Z".parse().unwrap(), "pul-04");
        assert!(is_run_id(&id));
        for bad in [
            "notes",
            "20261130T142233000000001Z-pul-05",
            "20261130T14223300000000XZ-pul-01",
            "",
        ] {
            assert!(!is_run_id(bad), "{bad}");
        }
    }

    #[test]
    fn fresh_run_id_skips_existing_records() {
        let dir = tempfile::tempdir().unwrap();
        let (_, a) = fresh_run_id(dir.path(), "PUL-02", "pul-02");
        let d = dir.path().join(paths::METRICS_DIR).join("PUL-02");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(format!("{a}.json")), "{}").unwrap();
        let (_, b) = fresh_run_id(dir.path(), "PUL-02", "pul-02");
        assert_ne!(a, b);
    }

    #[test]
    fn write_refuses_to_overwrite_a_run() {
        let dir = root_with_metrics_schema();
        let rec = sample("20261130T142233000000001Z-pul-02");
        let path = write(dir.path(), &rec).unwrap();
        assert!(path.ends_with("results/metrics/PUL-02/20261130T142233000000001Z-pul-02.json"));
        assert!(write(dir.path(), &rec).is_err());
    }

    #[test]
    fn write_rejects_schema_invalid_record() {
        let dir = root_with_metrics_schema();
        let mut rec = sample("20261130T142233000000001Z-pul-02");
        rec.epic = "PUL-09".into();
        assert!(write(dir.path(), &rec).is_err());
    }

    #[test]
    fn csv_gets_header_once_then_appends_rows() {
        let dir = tempfile::tempdir().unwrap();
        append_csv(dir.path(), &sample("r1")).unwrap();
        append_csv(dir.path(), &sample("r2")).unwrap();
        let text = fs::read_to_string(dir.path().join(paths::METRICS_CSV)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], CSV_HEADER);
        assert_eq!(lines.len(), 5);
        assert_eq!(
            lines[1],
            "r1,PUL-02,h,,2026-11-30T14:22:33.123Z,raw_bytes,3670016,B"
        );
        assert!(lines[4].starts_with("r2,PUL-02,"));
    }

    #[test]
    fn csv_refuses_wrong_header() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(paths::METRICS_CSV);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "a,b,c\n").unwrap();
        assert!(append_csv(dir.path(), &sample("r1")).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "a,b,c\n");
    }
}
