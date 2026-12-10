# neon-pulse

Neon Pulse is a general-purpose network transport for moving files and other binary data between hosts. The workload in this repository is seeded synthetic data: every payload is generated from a fixed seed, so runs are repeatable on any machine.

## Experiment contract (LAB-01)

Every Neon Pulse V1 epic (PUL-01, PUL-02, PUL-04) measures against the same frozen inputs and reports in the same format. The pieces:

| Path | What it is |
|---|---|
| `contract/experiment.toml` | The frozen contract: seed 1234, the commit it was frozen at, pinned tool versions |
| `schema/metrics.schema.json` | One schema for every epic's run record |
| `schema/manifest.schema.json` | Schema for a host's hardware manifest |
| `results/manifests/<hostname>.json` | One manifest per lab host (committed) |
| `results/metrics/<EPIC>/<run_id>.json` | One record per baseline run, pass or fail (committed) |
| `results/metrics/metrics.csv` | The same metrics, one row per metric (`run_id,epic,host,git_rev,started_at,metric,value,unit`) |
| `results/HARDWARE.md` | Human summary of every host, plus what each one lacks |

### Prerequisites

- Rust 1.94 (`rustup`), for `neon-lab`.
- iperf3 for network numbers (`brew install iperf3`, `apt install iperf3`, or the Windows build from iperf.fr). Without it the manifest records `null` and a gap; it does not fail.

### Hardware manifest (run on each host)

Run the collector on the machine itself; it writes `results/manifests/<hostname>.json`:

```sh
./run.sh manifest --role worker                           # macOS / Linux
cargo run --release -p neon-lab -- manifest --role desktop  # Windows (PowerShell; no bash needed)
```

Commit the file, then summarise it in `results/HARDWARE.md`.

To measure the network from the coordinator (Mannys-Mac-Pro.local) to the other hosts:

1. On each peer, start a one-shot iperf3 server: `iperf3 -s -1` (it exits after one test, so nothing is left listening).
2. On the Mac Pro: `./run.sh manifest --role dev/coordinator --peers <linux-host>,Mannys-macbook-pro.local,<windows-host>`.

Each peer gets at most 10 s. A peer that does not answer is recorded as `"status": "unreachable"` and the command still succeeds.

### Baselines

```sh
./run.sh pul-01   # plain TCP loopback throughput + RTT (256 MiB)
./run.sh pul-02   # raw round trip of a seeded 4 MiB byte payload (no codec)
./run.sh pul-04   # gate: latest PUL-01 and PUL-02 records are valid, passing, and made under the current contract
./run.sh all      # PUL-01, PUL-02 and PUL-04 in order, stopping at the first failure
```

Baselines run on macOS and Linux. Each one verifies the contract first, writes a schema-valid record (a failed run is recorded with `"status": "fail"`), appends its CSV rows, and exits non-zero if it failed.

Other commands:

```sh
target/release/neon-lab validate <file.json>   # check a record or manifest; prints the failing JSON path
target/release/neon-lab contract verify        # check the contract's git_rev and seed
```

### Re-freezing the contract

The contract changes only on purpose. Every record carries `contract_sha256` (the sha256 of `contract/experiment.toml`), so after a re-freeze the PUL-04 gate rejects results made under the old contract until the baselines are re-run.

1. Edit `contract/experiment.toml`: any changed `[tools]` pins, and `git_rev` (the current `git rev-parse HEAD`).
2. Check it: `target/release/neon-lab contract verify`.
3. Commit the contract on its own, then run `./run.sh all` and commit the new `results/metrics/` records.

## License

MIT. See [LICENSE](LICENSE).
