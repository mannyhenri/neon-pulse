//! Subprocess and network probes. Every external command runs through `run_with_timeout`, so a
//! dead peer or a hung tool can never stall `neon-lab manifest`.

use std::io::Read;
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

// Time budget for `neon-lab manifest`. Probes run in parallel, so a run takes roughly the slowest
// branch: a peer (PING_TIMEOUT + PEER_IPERF_TIMEOUT = 10 s), well under the 30 s the AC-4
// acceptance test allows.
pub const TOOL_TIMEOUT: Duration = Duration::from_secs(5);
pub const PING_TIMEOUT: Duration = Duration::from_secs(3);
pub const PEER_IPERF_TIMEOUT: Duration = Duration::from_secs(7);
pub const LOOPBACK_IPERF_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Run `cmd`, killing it after `limit`. None if it cannot start or times out.
pub fn run_with_timeout(cmd: &mut Command, limit: Duration) -> Option<Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let mut stderr = child.stderr.take()?;
    let out = thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let err = thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });

    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    status.map(|s| Output {
        success: s.success(),
        stdout,
        stderr,
    })
}

/// First non-empty line of `<program> <args>` (stdout, else stderr), within 5 s.
pub fn tool_version(program: &str, args: &[&str]) -> Option<String> {
    let out = run_with_timeout(Command::new(program).args(args), TOOL_TIMEOUT)?;
    if !out.success {
        return None;
    }
    let first_line = [&out.stdout, &out.stderr]
        .into_iter()
        .flat_map(|s| s.lines())
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(String::from);
    first_line
}

/// Peer names go to ping/iperf3 as argv; refuse anything that could be read as an option.
pub fn valid_peer(host: &str) -> bool {
    let mut chars = host.chars();
    host.len() <= 253
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

/// One ICMP echo, capped at 3 s overall.
pub fn ping_ms(host: &str) -> Option<f64> {
    let mut cmd = Command::new("ping");
    if cfg!(windows) {
        cmd.args(["-n", "1", "-w", "2000"]);
    } else if cfg!(target_os = "macos") {
        cmd.args(["-c", "1", "-t", "2"]);
    } else {
        cmd.args(["-c", "1", "-W", "2"]);
    }
    let out = run_with_timeout(cmd.arg(host), PING_TIMEOUT)?;
    if !out.success {
        return None;
    }
    parse_ping_ms(&out.stdout)
}

/// `time=0.055 ms` (macOS/Linux), `time=1ms` or `time<1ms` (Windows).
pub fn parse_ping_ms(text: &str) -> Option<f64> {
    let at = text.find("time=").or_else(|| text.find("time<"))? + 5;
    let num: String = text[at..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num.parse().ok()
}

/// iperf3 client run of 1 s; Mbit/s received, or None. The caller caps the whole call.
pub fn iperf3_mbps(host: &str, port: Option<u16>, limit: Duration) -> Option<f64> {
    let mut cmd = Command::new("iperf3");
    cmd.args(["-c", host, "-J", "-t", "1", "--connect-timeout", "3000"]);
    if let Some(p) = port {
        cmd.args(["-p", &p.to_string()]);
    }
    let out = run_with_timeout(&mut cmd, limit)?;
    parse_iperf3_mbps(&out.stdout)
}

pub fn parse_iperf3_mbps(json: &str) -> Option<f64> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if v.get("error").is_some() {
        return None;
    }
    let bps = v["end"]["sum_received"]["bits_per_second"].as_f64()?;
    (bps > 0.0).then_some(bps / 1e6)
}

/// Throughput through a one-shot iperf3 server bound to 127.0.0.1 on a free port.
pub fn loopback_iperf3_mbps() -> Option<f64> {
    let port = TcpListener::bind("127.0.0.1:0")
        .ok()?
        .local_addr()
        .ok()?
        .port();
    let mut server = Command::new("iperf3")
        .args(["-s", "-1", "-B", "127.0.0.1", "-p", &port.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // The server needs a moment to listen; retry the client briefly instead of guessing a delay.
    let mut result = None;
    for _ in 0..10 {
        result = iperf3_mbps("127.0.0.1", Some(port), LOOPBACK_IPERF_TIMEOUT);
        if result.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while matches!(server.try_wait(), Ok(None)) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    let _ = server.kill();
    let _ = server.wait();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_names_cannot_smuggle_options_or_shell() {
        for ok in [
            "lab-box-1",
            "Mannys-macbook-pro.local",
            "203.0.113.1",
            "fe80::1",
        ] {
            assert!(valid_peer(ok), "{ok}");
        }
        for bad in [
            "",
            "-oProxyCommand=x",
            "a;b",
            "$(x)",
            "a b",
            "../x",
            "host/1",
        ] {
            assert!(!valid_peer(bad), "{bad}");
        }
    }

    #[test]
    fn parses_ping_output_for_each_os() {
        let macos = "64 bytes from 127.0.0.1: icmp_seq=0 ttl=64 time=0.055 ms";
        let linux = "64 bytes from 10.0.0.2: icmp_seq=1 ttl=64 time=0.214 ms";
        let windows = "Reply from 10.0.0.2: bytes=32 time<1ms TTL=128";
        let windows2 = "Reply from 10.0.0.2: bytes=32 time=12ms TTL=128";
        assert_eq!(parse_ping_ms(macos), Some(0.055));
        assert_eq!(parse_ping_ms(linux), Some(0.214));
        assert_eq!(parse_ping_ms(windows), Some(1.0));
        assert_eq!(parse_ping_ms(windows2), Some(12.0));
        assert_eq!(parse_ping_ms("Request timeout for icmp_seq 0"), None);
    }

    #[test]
    fn parses_iperf3_json() {
        let ok = r#"{"end": {"sum_received": {"bits_per_second": 38469300188.6}}}"#;
        let err = r#"{"start": {}, "end": {}, "error": "unable to connect to server"}"#;
        assert_eq!(parse_iperf3_mbps(ok), Some(38469.3001886));
        assert_eq!(parse_iperf3_mbps(err), None);
        assert_eq!(parse_iperf3_mbps("not json"), None);
    }

    /// Every subprocess in the product code must be time-bounded: the only places allowed to
    /// start one are `run_with_timeout` and the loopback iperf3 server (killed at a deadline),
    /// both in this file. Any other `.spawn()/.output()/.status()` would be an unbounded call.
    #[test]
    fn every_subprocess_goes_through_a_timeout() {
        fn product_code(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    product_code(&path, out);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    out.push((path.display().to_string(), without_test_modules(&text)));
                }
            }
        }
        /// Drop each `#[cfg(test)] mod … { … }` block (brace-matched), keeping code after it.
        fn without_test_modules(text: &str) -> String {
            let mut out = String::new();
            let mut rest = text;
            while let Some(at) = rest.find("#[cfg(test)]") {
                out.push_str(&rest[..at]);
                let after = &rest[at..];
                let Some(open) = after.find('{') else {
                    return out;
                };
                let mut depth = 0;
                let mut end = after.len();
                for (i, c) in after[open..].char_indices() {
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = open + i + 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                rest = &after[end..];
            }
            out.push_str(rest);
            out
        }

        let mut files = Vec::new();
        product_code(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
            &mut files,
        );
        assert!(files.len() >= 14, "scanned too few files: {}", files.len());

        let calls = [".spawn()", ".output()", ".status()"];
        let mut spawns_in_net = 0;
        for (path, code) in &files {
            for call in calls {
                let n = code.matches(call).count();
                if path.ends_with("/net.rs") && call == ".spawn()" {
                    spawns_in_net = n;
                } else {
                    assert_eq!(n, 0, "{path}: unbounded {call}; use net::run_with_timeout");
                }
            }
        }
        assert_eq!(
            spawns_in_net, 2,
            "net.rs: run_with_timeout + loopback iperf3 server"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hung_commands_are_killed_at_the_limit() {
        let start = Instant::now();
        let out = run_with_timeout(Command::new("sleep").arg("5"), Duration::from_millis(200));
        assert!(out.is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn missing_program_is_none_not_an_error() {
        assert_eq!(tool_version("neon-lab-no-such-tool", &["--version"]), None);
    }
}
