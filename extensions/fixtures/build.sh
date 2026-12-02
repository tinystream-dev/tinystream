#!/bin/sh
# Builds the extensions the server's tests run into extensions/fixtures. Without them, those tests
# skip.
set -eu

cd "$(dirname "$0")/.."
cargo build --locked --release --target wasm32-wasip2 -p probe -p sdk-probe
built="${CARGO_TARGET_DIR:-target}/wasm32-wasip2/release"
cp "$built/probe.wasm" fixtures/probe.wasm
cp "$built/sdk_probe.wasm" fixtures/sdk.wasm
