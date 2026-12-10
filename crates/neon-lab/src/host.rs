//! Facts about the machine and checkout a run happens on.

use std::path::Path;
use std::process::Command;

use crate::net::{run_with_timeout, TOOL_TIMEOUT};

pub fn hostname() -> String {
    hostname::get()
        .map(|h| h.to_string_lossy().into_owned())
        .ok()
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "unknown-host".into())
}

/// HEAD of the checkout at `root`, or None outside a git checkout.
pub fn git_rev(root: &Path) -> Option<String> {
    let out = run_with_timeout(
        Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(root),
        TOOL_TIMEOUT,
    )?;
    let rev = out.stdout.trim().to_string();
    (out.success && rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit())).then_some(rev)
}
