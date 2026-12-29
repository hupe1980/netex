# netex — task runner. `just ci` is what CI runs.

set shell := ["bash", "-euo", "pipefail", "-c"]

# Kept in step with `rust-version` in Cargo.toml.
msrv := "1.89"

[private]
default:
    @just --list --unsorted

# Everything CI runs.
ci: lint test msrv doc deny python site

# Format, and deny all warnings.
lint:
    cargo fmt --all --check
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo clippy --locked -p netex -- -D warnings

# All tests, with and without the command.
test:
    cargo test --locked -p netex --all-features
    cargo test --locked -p netex

# Build and test with the oldest supported Rust.
msrv:
    cargo +{{ msrv }} test --locked -p netex --all-features

# The documentation, as docs.rs builds it.
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --locked -p netex --all-features --no-deps

# Advisories, licences, sources. Needs cargo-deny.
deny:
    cargo deny check

# Build, lint, type-check and test the Python package. Needs uv.
python:
    bash scripts/python-check.sh

# Check every link of the site and build it. Needs zola.
site:
    cd site && zola check --skip-external-links && zola build

# Serve the site at http://127.0.0.1:1111.
site-serve:
    cd site && zola serve

# Fuzz each target for some seconds. Needs nightly and cargo-fuzz.
fuzz seconds="60":
    bash scripts/fuzz.sh {{ seconds }}

# Check deliveries and print time and memory; NETEX_CLI=path compares with netex-cli of netex-rs.
bench +deliveries:
    bash scripts/bench.sh {{ deliveries }}
