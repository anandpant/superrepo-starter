#!/bin/sh
set -eu
cd "$(dirname "$0")"

cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
unset MALLARD_ASK_MODEL
cargo run --locked -p mallard-bill --example foundry
