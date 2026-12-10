//! OS name and tool-version probes.

use crate::net::tool_version;

pub const OS_NAME: &str = if cfg!(target_os = "macos") {
    "macos"
} else if cfg!(windows) {
    "windows"
} else {
    "linux"
};

/// Version strings for the tools the contract pins, probed in parallel.
pub fn tool_versions() -> Vec<(&'static str, Option<String>)> {
    const TOOLS: [&str; 3] = ["rustc", "cargo", "iperf3"];
    std::thread::scope(|s| {
        let handles: Vec<_> = TOOLS
            .iter()
            .map(|tool| (*tool, s.spawn(|| tool_version(tool, &["--version"]))))
            .collect();
        handles
            .into_iter()
            .map(|(name, h)| (name, h.join().unwrap_or(None)))
            .collect()
    })
}
