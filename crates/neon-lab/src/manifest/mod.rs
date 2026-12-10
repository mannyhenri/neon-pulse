//! `neon-lab manifest`: what this host has, collected locally and written to
//! `<out>/<hostname>.json` (default `results/manifests`).
//!
//! ```text
//!   sysinfo (os/cpu/ram) ─┐
//!   tool versions (5 s cap each, parallel) ─┼─► manifest ─► self-validate ─► <hostname>.json
//!   loopback ping + iperf3 (-t 1) ─┤
//!   peers (≤10 s each, parallel) ─┘
//! ```

mod probes;

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use anyhow::{bail, Context, Result};
use chrono::{SecondsFormat, Utc};
use serde_json::{json, Map};
use sysinfo::System;

use crate::{host, net, paths, schema};

pub struct Options {
    pub out: Option<PathBuf>,
    pub peers: Vec<String>,
    pub role: Option<String>,
}

struct Peer {
    host: String,
    ping_ms: Option<f64>,
    iperf3_mbps: Option<f64>,
    valid: bool,
}

pub fn collect(root: &Path, opts: &Options) -> Result<PathBuf> {
    let hostname = host::hostname();
    let (sys, tools, loopback, peers) = thread::scope(|s| {
        let tools = s.spawn(probes::tool_versions);
        let loopback = s.spawn(|| (net::loopback_iperf3_mbps(), net::ping_ms("127.0.0.1")));
        let peers: Vec<_> = opts
            .peers
            .iter()
            .map(|h| s.spawn(move || probe_peer(h)))
            .collect();
        let sys = System::new_all();
        (
            sys,
            tools.join().unwrap_or_default(),
            loopback.join().unwrap_or((None, None)),
            peers
                .into_iter()
                .filter_map(|h| h.join().ok())
                .collect::<Vec<_>>(),
        )
    });

    let mut gaps = Vec::new();
    for (tool, version) in &tools {
        if version.is_none() {
            gaps.push(format!("{tool}: not found"));
        }
    }
    if loopback.0.is_none() {
        gaps.push("loopback iperf3 throughput not measured".into());
    }
    for p in &peers {
        match (
            p.valid,
            p.ping_ms.is_some() || p.iperf3_mbps.is_some(),
            p.iperf3_mbps,
        ) {
            (false, _, _) => gaps.push(format!("peer {}: invalid host name, not probed", p.host)),
            (true, false, _) => gaps.push(format!("peer {}: unreachable", p.host)),
            (true, true, None) => gaps.push(format!(
                "peer {}: no iperf3 server answered (run `iperf3 -s -1` there)",
                p.host
            )),
            _ => {}
        }
    }

    let cpu_model = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "unknown".into());
    let manifest = json!({
        "schema_version": schema::SCHEMA_VERSION,
        "hostname": hostname,
        "role": opts.role,
        "os": {
            "name": probes::OS_NAME,
            "version": System::long_os_version().or_else(System::os_version),
            "kernel": System::kernel_version(),
            "arch": std::env::consts::ARCH,
        },
        "cpu": { "model": cpu_model, "cores": sys.cpus().len().max(1) },
        "ram_bytes": sys.total_memory(),
        "tool_versions": tools.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<Map<_, _>>(),
        "network": {
            "loopback": { "iperf3_throughput_mbps": loopback.0, "ping_rtt_ms": loopback.1 },
            "peers": peers.iter().map(|p| {
                let reachable = p.ping_ms.is_some() || p.iperf3_mbps.is_some();
                json!({
                    "host": p.host,
                    "status": if reachable { "reachable" } else { "unreachable" },
                    "iperf3_throughput_mbps": p.iperf3_mbps,
                    "ping_rtt_ms": p.ping_ms,
                })
            }).collect::<Vec<_>>(),
        },
        "gaps": gaps,
        "git_rev": host::git_rev(root),
        "collected_at": Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
    });

    let errors = schema::check(root, schema::Kind::Manifest, &manifest)?;
    if !errors.is_empty() {
        bail!(
            "internal error: manifest does not match its schema: {}",
            errors.join("; ")
        );
    }
    let dir = opts
        .out
        .clone()
        .unwrap_or_else(|| root.join(paths::MANIFESTS_DIR));
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(format!("{}.json", file_stem(&hostname)));
    fs::write(&path, serde_json::to_string_pretty(&manifest)? + "\n")
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

/// Ping and iperf3 for one peer; together capped well inside 10 s (3 s + 7 s).
fn probe_peer(host: &str) -> Peer {
    if !net::valid_peer(host) {
        return Peer {
            host: host.into(),
            ping_ms: None,
            iperf3_mbps: None,
            valid: false,
        };
    }
    Peer {
        host: host.into(),
        ping_ms: net::ping_ms(host),
        iperf3_mbps: net::iperf3_mbps(host, None, net::PEER_IPERF_TIMEOUT),
        valid: true,
    }
}

/// The hostname as a safe file name: `[A-Za-z0-9._-]`, never empty or a dot path.
fn file_stem(hostname: &str) -> String {
    let s: String = hostname
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.trim_matches('.').is_empty() {
        "unknown-host".into()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostname_becomes_a_safe_file_stem() {
        assert_eq!(file_stem("Mannys-Mac-Pro.local"), "Mannys-Mac-Pro.local");
        assert_eq!(file_stem("DESKTOP-AB12"), "DESKTOP-AB12");
        assert_eq!(file_stem("a/../b"), "a_.._b");
        assert_eq!(file_stem(".."), "unknown-host");
        assert_eq!(file_stem(""), "unknown-host");
    }

    #[test]
    fn invalid_peer_is_not_probed() {
        let p = probe_peer("-oProxyCommand=x");
        assert!(!p.valid && p.ping_ms.is_none() && p.iperf3_mbps.is_none());
    }
}
