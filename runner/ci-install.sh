#!/bin/sh
# The pinned crate supplies this command and its harness-ci profile together.
set -eu
root=${1:?missing private install folder}
CARGO_TARGET_DIR="$root/target" CARGO_BUILD_BUILD_DIR="$root/build" \
    cargo install --locked --path . --bin harness --profile harness-ci --root "$root"
