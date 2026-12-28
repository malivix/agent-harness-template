#!/usr/bin/env bash
# Run only in a disposable Linux job. Use a fresh project for each install.
set -euo pipefail
template=$(cd "$(dirname "$0")/.." && pwd)
if (( $# > 1 )); then echo "usage: $0 [archive-folder]" >&2; exit 2; fi
work=$(realpath "$(mktemp -d)")
trap 'rm -rf -- "$work"' EXIT
runner=$(realpath "$(command -v harness)")
source_args=(--download)
if [[ $# == 1 ]]; then source_args=(--archives "$(realpath "$1")"); fi

check_tools() {
    sha256sum --check expected
    diff -ru records .harness/tools/sha256
}

prepare() {
    mkdir "$work/$1"
    cd "$work/$1"
    git init -q -b main
    "$runner" init --from "$template" --name sample --owner example \
        --packs core,rust --layout repo --vcs git --yes
    python3 -I -B - "$template/tools/ci_releases.toml" "$1" "$(git -C "$template" rev-parse HEAD)" <<'PY'
from pathlib import Path
import platform, sys, tomllib

# A detached preview can lack a published branch. Pin only this disposable fixture.
project = Path("harness/project.toml")
text = project.read_text().replace('runner_rev = ""', f'runner_rev = "{sys.argv[3]}"', 1)
project.write_text(text.replace('template_repo = ""', 'template_repo = "https://example.invalid/team/template.git"', 1))
catalog = tomllib.loads(Path(sys.argv[1]).read_text())
records = Path("records")
records.mkdir()
for name in ("cargo-deny", "cargo-llvm-cov", "cargo-nextest", "lychee"):
    digest = catalog[name][platform.machine()]["binary"]
    scheduled = sys.argv[2] == "scheduled"
    status = "already installed"
    # Only the check `diff-coverage` uses cargo-llvm-cov, and it runs on request or on a schedule.
    if name in ("cargo-llvm-cov", "lychee") and not scheduled:
        status = "skipped, only the scheduled tier uses it"
    # CI stages each release but Lychee, so that a project can run coverage in a pull request.
    if name != "lychee" or scheduled:
        (records / name).write_text(digest + "\n")
        with open("expected", "a") as out:
            print(digest, ".harness/tools/bin/" + name, file=out)
    with open("report", "a") as out:
        print(f"{name} {catalog[name]['version']}: {status}", file=out)
PY
    python3 -I -B "$template/tools/plan_ci_releases.py" "$(uname -m)" "$work/$1.patch"
    git apply --check "$work/$1.patch"
    git apply "$work/$1.patch"
    "$runner" sync
    "$runner" sync --check --fail-held
    local tier=()
    if [[ $1 == scheduled ]]; then tier=(--scheduled); fi
    echo "Stage $1 tools"
    time env -u GITHUB_JOB python3 -I -B "$template/tools/ci_releases.py" "${source_args[@]}" "${tier[@]}"
    shift
    check_tools
    echo "Check staged tools"
    time "$runner" tools install "$@" | tee actual
    diff -u report actual
    check_tools
}
check_store() (
    local helper="$template/tools/ci_tools.py" pin staged
    mkdir "$work/images" "$work/reuse"
    pin=$(python3 -I -B "$helper" .harness/tools/bin --fingerprint)
    staged=$(python3 -I -B "$helper" .harness/tools/bin --stage "$work/images")
    test "$pin" = "$staged"
    cp -R harness expected records report "$work/reuse/"
    cd "$work/reuse"
    git init -q -b main
    python3 -I -B "$helper" "$work/images/$pin" --require "$pin"
    check_tools
    "$runner" tools install --skip-scheduled > actual
    diff -u report actual
    check_tools
    echo "Restored the staged Rust image with identical hashes and installer report"
)

check_outage() (
    mv .harness/tools "$work/first-tools"
    mkdir "$work/offline"
    printf '%s\n' '#!/bin/sh' 'echo attempt >> requested' 'exit 28' > "$work/offline/curl"
    chmod +x "$work/offline/curl"
    export PATH="$work/offline:$PATH"
    python3 -I -B "$template/tools/ci_releases.py" --download --scheduled | tee outage
    test "$(wc -l < requested)" -eq 1
    grep -Fq 'lychee release miss' outage
    check_tools
    if "$runner" tools install --timeout-s 15 > installer 2>&1; then exit 1; fi
    grep -Fq "cannot install \`lychee\`" installer
    test "$(wc -l < requested)" -eq 2
    test ! -e .harness/tools/bin/lychee
    echo "Offline trial kept three tools and reported the failed Lychee install"
)

if (( $# == 0 )); then
    export HARNESS_RELEASE_CACHE="$work/cache"
    mkdir "$HARNESS_RELEASE_CACHE"
fi
prepare pr --skip-scheduled
test ! -e .harness/tools/bin/lychee
check_store
if (( $# == 0 )); then check_outage; fi
prepare scheduled

# A command error alone cannot prove that the tool found the planted fault.
reject() {
    local evidence=$1
    shift
    if "$@" > result 2>&1; then
        echo "missed fault: $evidence" >&2
        exit 1
    fi
    grep -Fq -- "$evidence" result || { tail -20 result >&2; exit 1; }
    echo "detected by ${1##*/}: $evidence"
}

export CARGO_NET_OFFLINE=true CARGO_LLVM_COV_SETUP=no
bin=$PWD/.harness/tools/bin
mkdir src
cat > Cargo.toml <<'TOML'
[package]
name = "sample"
edition = "2024"
version = "0.1.0"
license = "MIT"
TOML
printf 'pub fn value() -> u8 { 2 }\n#[test] fn exact() { assert_eq!(value(), 1, "wrong sample value"); }\n' > src/lib.rs
cargo generate-lockfile --offline

test_all=("$bin/cargo-nextest" nextest run --locked --profile default --retries 0 --no-tests=fail --workspace)
coverage=("$bin/cargo-llvm-cov" llvm-cov --locked --workspace --json)
reject 'wrong sample value' "${test_all[@]}"
reject 'wrong sample value' "${coverage[@]}"
sed -i 's/{ 2 }/{ 1 }/' src/lib.rs
"${test_all[@]}"
"${coverage[@]}" > coverage.json
python3 -I -B - <<'PY'
import json
with open("coverage.json") as report:
    lines = json.load(report)["data"][0]["totals"]["lines"]
if not lines["count"] or lines["covered"] != lines["count"]:
    raise SystemExit("incomplete sample coverage")
PY

policy=("$bin/cargo-deny" --locked --offline --format json --color never --log-level info check licenses bans sources)
printf '[licenses]\nallow = []\n' > deny.toml
reject '"code":"rejected"' "${policy[@]}"
printf '[licenses]\nallow = ["MIT"]\n' > deny.toml
"${policy[@]}"
printf '[bans]\ndeny = [{ name = "sample" }]\n' >> deny.toml
reject '"code":"banned"' "${policy[@]}"
sed -i '/^\[bans\]/,$d' deny.toml
"${policy[@]}"

echo '[bad](missing.md)' > README.md
reject 'File not found.' "$bin/lychee" --offline README.md
echo '[ok](README.md)' > README.md
"$bin/lychee" --offline README.md
