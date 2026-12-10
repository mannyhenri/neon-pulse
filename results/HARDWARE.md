# Lab hardware inventory (LAB-01)

One section per lab host, summarised from its manifest in `results/manifests/<hostname>.json`. Facts are recorded as found. No rule says what hardware is "supported"; the gaps lists only say what is missing.

To fill a pending section: on that host, start an iperf3 server for the coordinator if you want network numbers (`iperf3 -s -1`), then run `./run.sh manifest --role <role>` (on Windows: `cargo run --release -p neon-lab -- manifest --role <role>`), commit the new JSON file, and copy its facts here.

## Mannys-Mac-Pro.local (dev/coordinator)

**pending: run ./run.sh manifest on this host**

## Linux worker

**pending: run ./run.sh manifest on this host**

## Mannys-macbook-pro.local

**pending: run ./run.sh manifest on this host** (confirm the real hostname; the manifest file name uses whatever the OS reports)

## Windows desktop

**pending: run ./run.sh manifest on this host** (Windows: `cargo run --release -p neon-lab -- manifest`, since `run.sh` needs bash; baselines are not run on Windows)
