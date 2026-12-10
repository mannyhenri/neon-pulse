# Lab hardware inventory (LAB-01)

One section per lab host, summarised from its manifest in `results/manifests/<hostname>.json`. Facts are recorded as found. No rule says what hardware is "supported"; the gaps lists only say what is missing.

To fill a pending section: on that host, start an iperf3 server for the coordinator if you want network numbers (`iperf3 -s -1`), then run `./run.sh manifest --role <role>` (on Windows: `cargo run --release -p neon-lab -- manifest --role <role>`), commit the new JSON file, and copy its facts here.

## Mannys-Mac-Pro.local (dev/coordinator)

Source: `results/manifests/Mannys-Mac-Pro.local.json`, collected 2026-12-10T16:33:40Z at `64e9f17`.

| | |
|---|---|
| OS | macOS 26.7 (kernel 25.6.0), x86_64 |
| CPU | Intel(R) Xeon(R) W-3265M CPU @ 2.70GHz, 48 logical cores |
| RAM | 96 GiB (103,079,215,104 bytes) |
| Loopback | iperf3 39,578 Mbit/s; ping RTT 0.069 ms |
| Peers | not measured yet. Run `./run.sh manifest --role dev/coordinator --peers <linux-host>,Mannys-macbook-pro.local,<windows-host>` while `iperf3 -s -1` runs on each peer |
| Tools | rustc 1.94.0, cargo 1.94.0, iperf3 3.22.1 |

**Not supported / gaps**
- Peer links not yet measured (see above).

## Linux worker

**pending: run ./run.sh manifest on this host**

## Mannys-macbook-pro.local

**pending: run ./run.sh manifest on this host** (confirm the real hostname; the manifest file name uses whatever the OS reports)

## Windows desktop

**pending: run ./run.sh manifest on this host** (Windows: `cargo run --release -p neon-lab -- manifest`, since `run.sh` needs bash; baselines are not run on Windows)
