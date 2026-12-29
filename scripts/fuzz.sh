#!/usr/bin/env bash
# Fuzz all targets side by side for some seconds, starting from the test data. Needs nightly and cargo-fuzz.
set -euo pipefail
cd "$(dirname "$0")/.."
seconds="${1:-60}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/fuzz/target}"
mkdir -p fuzz/corpus/{check_xml,check_zip,read_xml}
for target in check_xml read_xml; do
    cp tests/data/good/line-1.xml "fuzz/corpus/$target/good.xml"
    cp tests/data/broken/line-1.xml "fuzz/corpus/$target/broken.xml"
done
python3 - <<'PY'
import zipfile
for name in ("good", "broken"):
    with zipfile.ZipFile(f"fuzz/corpus/check_zip/{name}.zip", "w", zipfile.ZIP_DEFLATED) as archive:
        archive.write(f"tests/data/{name}/line-1.xml", "line-1.xml")
        archive.write(f"tests/data/{name}/stops.xml", "stops.xml")
PY
cargo +nightly fuzz build
pids=()
for target in check_xml check_zip read_xml; do
    cargo +nightly fuzz run "$target" -- -dict=fuzz/netex.dict -max_total_time="$seconds" -max_len=16384 -timeout=10 -rss_limit_mb=1024 -print_final_stats=1 \
        >"$CARGO_TARGET_DIR/$target.log" 2>&1 &
    pids+=($!)
done
failed=0
for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
tail -n 12 "$CARGO_TARGET_DIR"/{check_xml,check_zip,read_xml}.log
exit "$failed"
