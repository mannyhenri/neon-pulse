//! neon-lab: the LAB-01 experiment contract tooling for Neon Pulse.
//!
//! Every path is resolved relative to a `root` directory (the repo root; the CLI passes the
//! current working directory), so the tool can run inside any checkout or copy of it.

pub mod baseline;
pub mod contract;
pub mod host;
pub mod manifest;
pub mod net;
pub mod paths;
pub mod record;
pub mod schema;
