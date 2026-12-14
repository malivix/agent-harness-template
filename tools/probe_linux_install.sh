#!/usr/bin/env bash
# Run only in a disposable Linux job. Use a fresh project for each install.
set -euo pipefail
template=$(cd "$(dirname "$0")/.." && pwd)
if (( $# > 1 )); then echo "usage: $0 [archive-folder]" >&2; exit 2; fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
runner=$(realpath "$(command -v harness)")
source_args=(--download)
if [[ $# == 1 ]]; then source_args=(--archives "$(realpath "$1")"); fi

prepare() {
    mkdir "$work/$1"
    cd "$work/$1"
    git init -q -b main
    "$runner" init --from "$template" --name sample --owner example \
        --packs core,rust --layout repo --vcs git --yes
    python3 -I -B - "$template/tools/ci_releases.toml" "$1" <<'PY'
from pathlib import Path
import platform, sys, tomllib

pins = Path("harness/tools.toml")
text = pins.read_text()
catalog = tomllib.loads(Path(sys.argv[1]).read_text())
records = Path("records")
records.mkdir()
for name in ("cargo-deny", "cargo-llvm-cov", "cargo-nextest", "lychee"):
    table = f"[tool.{name}]"
    digest = catalog[name][platform.machine()]["binary"]
    text = text.replace(table, f'{table}\nsha256 = "{digest}"')
    if name != "lychee" or sys.argv[2] == "scheduled":
        status = "already installed"
        (records / name).write_text(digest + "\n")
        with open("expected", "a") as out:
            print(digest, ".harness/tools/bin/" + name, file=out)
    else:
        status = "skipped, only the scheduled tier uses it"
    with open("report", "a") as out:
        print(f"{name} {catalog[name]['version']}: {status}", file=out)
pins.write_text(text)
PY
    local tier=()
    if [[ $1 == scheduled ]]; then tier=(--scheduled); fi
    echo "Stage $1 tools"
    time env -u GITHUB_JOB python3 -I -B "$template/tools/ci_releases.py" "${source_args[@]}" "${tier[@]}"
    shift
    sha256sum --check expected
    diff -ru records .harness/tools/sha256
    echo "Check staged tools"
    time "$runner" tools install "$@" | tee actual
    diff -u report actual
    sha256sum --check expected
    diff -ru records .harness/tools/sha256
}
prepare pr --skip-scheduled
test ! -e .harness/tools/bin/lychee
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
