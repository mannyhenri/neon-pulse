#!/usr/bin/env bash
# Neon Pulse LAB-01 run script: builds neon-lab (release) and runs one command.
#
#   ./run.sh pul-01|pul-02|pul-04   run one epic's reference baseline
#   ./run.sh all                    run PUL-01, PUL-02 and PUL-04 in order (stops at the first failure)
#   ./run.sh manifest [neon-lab manifest args]   collect this host's hardware manifest
#
# Results land in results/metrics/<EPIC>/<run_id>.json, results/metrics/metrics.csv and
# results/manifests/<hostname>.json. Run from anywhere; it works from the repo root.
set -euo pipefail

usage() {
  echo "usage: ./run.sh <pul-01|pul-02|pul-04|all|manifest> [args]" >&2
  exit 2
}

[ "$#" -ge 1 ] || usage
cmd="$1"
shift
case "$cmd" in
  pul-01 | pul-02 | pul-04 | all | manifest) ;;
  *) usage ;;
esac

cd "$(dirname "$0")"
cargo build --release --locked --quiet -p neon-lab
bin="${CARGO_TARGET_DIR:-target}/release/neon-lab"

case "$cmd" in
  all)
    for epic in pul-01 pul-02 pul-04; do
      "$bin" baseline "$epic"
    done
    ;;
  manifest) exec "$bin" manifest "$@" ;;
  *) exec "$bin" baseline "$cmd" ;;
esac
