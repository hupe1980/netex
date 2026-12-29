#!/usr/bin/env bash
# Check deliveries and print time and memory. With NETEX_CLI=path, `validate` of that netex-cli (netex-rs) as well.
# Whole countries to try it with: Luxembourg https://data.public.lu/fr/datasets/horaires-et-arrets-des-transport-publics-netex/,
# Switzerland https://data.opentransportdata.swiss/dataset/timetablenetex_2027, Germany https://archiv.opendata-oepnv.de/DELFI/
set -euo pipefail
[[ $# -gt 0 ]] || { echo "usage: bench.sh DELIVERY..." >&2; exit 2; }
root="$(cd "$(dirname "$0")/.." && pwd)"
cargo build --quiet --release --locked --features cli --manifest-path "$root/Cargo.toml"
netex="${CARGO_TARGET_DIR:-$root/target}/release/netex"

# Runs a command and prints its wall time and peak memory. Exit status 1 is a verdict, not a failure.
measure() {
    python3 - "$@" <<'PY'
import os, resource, subprocess, sys, time
started = time.monotonic()
done = subprocess.run(sys.argv[2:], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
seconds = time.monotonic() - started
peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss * (1 if sys.platform == "darwin" else 1024)
note = "" if done.returncode in (0, 1) else f"  exit status {done.returncode}"
print(f"{sys.argv[1]:<40} {seconds:8.2f} s {peak / 1e6:8.0f} MB{note}")
PY
}

for delivery in "$@"; do
    # The first run may read from the disk; the second one measures the check.
    "$netex" check "$delivery" >/dev/null || [[ $? == 1 ]]
    measure "$(basename "$delivery") netex" "$netex" check "$delivery"
    if [[ -n "${NETEX_CLI:-}" ]]; then
        measure "$(basename "$delivery") netex-cli" "$NETEX_CLI" validate "$delivery"
    fi
done
