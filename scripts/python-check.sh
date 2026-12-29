#!/usr/bin/env bash
# The Python package: build it in place, lint, type-check, test. Needs uv.
set -euo pipefail
cd "$(dirname "$0")/.."
for file in LICENSE-MIT LICENSE-APACHE; do
    cmp "$file" "python/licenses/$file" || { echo "copy $file to python/licenses/"; exit 1; }
done
# CI keeps the environment out of target/, which the Rust cache restores in part.
venv="${NETEX_VENV:-$PWD/target/python}"
export VIRTUAL_ENV="$venv"
uv venv -q --allow-existing --python 3.11 "$venv"
cd python
uv pip install -q --group pyproject.toml:dev
"$venv/bin/maturin" develop -q --uv --locked --release
"$venv/bin/ruff" format --check .
"$venv/bin/ruff" check .
"$venv/bin/mypy" netex tests
"$venv/bin/python" -m mypy.stubtest netex._native
"$venv/bin/pytest" -q
