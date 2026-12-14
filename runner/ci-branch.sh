#!/bin/sh
# This repository's Linux jobs build the branch. Adopters use ci-install.sh.
set -eu
root=$(mktemp -d "${RUNNER_TEMP:?}/branch.XXXXXXXX")
export CARGO_TARGET_DIR="$root/target"
export CARGO_BUILD_TARGET_DIR="$CARGO_TARGET_DIR"
export CARGO_BUILD_BUILD_DIR="$CARGO_TARGET_DIR"
profile=harness-ci
if [ "${GITHUB_JOB:?}" = fast ]; then
    profile=dev
fi
CARGO_INCREMENTAL=0 cargo install --locked --profile "$profile" --path runner --root "$root"
test -x "$root/bin/harness"
if [ "$GITHUB_JOB" = fast ]; then
    printf '%s\n' "CARGO_TARGET_DIR=$CARGO_TARGET_DIR" \
        "CARGO_BUILD_TARGET_DIR=$CARGO_BUILD_TARGET_DIR" \
        "CARGO_BUILD_BUILD_DIR=$CARGO_BUILD_BUILD_DIR" >> "${GITHUB_ENV:?}"
fi
printf '%s\n' "$root/bin" >> "${GITHUB_PATH:?}"
