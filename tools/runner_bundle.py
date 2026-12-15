"""Package a trusted native Cargo build. Never use this to inspect untrusted downloads."""

import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_runner

RUNNER = Path(__file__).resolve().parents[1] / "runner"


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def output(*args):
    return subprocess.check_output(args, cwd=RUNNER, timeout=15, text=True).strip()


def require(condition, code, repair):
    if not condition:
        raise SystemExit(f"runner-{code}: check failed\nhelp: {repair}")


def standalone_elf(report):
    """Reject an ELF interpreter or any shared library in readelf output."""
    words = report.split()
    return "LOAD" in words and "INTERP" not in words and "(NEEDED)" not in words


def native_header(binary, target):
    """Check the CPU before packaging, even on a host with translation."""
    with binary.open("rb") as stream:
        header = stream.read(64)
        if target.endswith("-linux-musl"):
            machine = b"\x3e\x00" if target.startswith("x86_64") else b"\xb7\x00"
            return header.startswith(b"\x7fELF\x02\x01") and header[18:20] == machine
        if target.endswith("-apple-darwin"):
            cpu = b"\x07" if target.startswith("x86_64") else b"\x0c"
            return header.startswith(b"\xcf\xfa\xed\xfe" + cpu + b"\x00\x00\x01")
        if target == "x86_64-pc-windows-msvc" and header.startswith(b"MZ"):
            stream.seek(int.from_bytes(header[60:64], "little"))
            return stream.read(6) == b"PE\x00\x00\x64\x86"
        return False


def doctor_ok(report, version):
    lines = report.splitlines()
    return (
        len(lines) == 3
        and lines[0] == f"runner: {version}"
        and lines[1].startswith("git version ")
        and lines[2].startswith("doctor: ok; no harness project here.")
    )


def package(revision, target, binary, destination):
    require(not os.path.lexists(destination), "output", "select an unused output path")
    host = platform.system(), platform.machine().lower()
    require(
        ci_runner.TARGETS.get(host) == target,
        "platform",
        "build on the matching native worker",
    )
    require(
        ci_runner.REVISION.fullmatch(revision)
        and output("git", "rev-parse", "HEAD") == revision,
        "revision",
        "use the full commit ID of this checkout",
    )
    require(
        binary.is_file()
        and not binary.is_symlink()
        and 0 < binary.stat().st_size <= ci_runner.MAX_EXECUTABLE,
        "binary",
        "use a regular file from the native release build",
    )
    version = tomllib.loads((RUNNER / "Cargo.toml").read_text())["package"]["version"]
    compiler = output("rustc", "-vV")
    host_target = target.replace("-linux-musl", "-linux-gnu")
    require(
        f"host: {host_target}" in compiler.splitlines(),
        "compiler",
        "use the native Rust toolchain",
    )
    with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
        work = Path(temp)
        bundle = work / "bundle"
        bundle.mkdir()
        info = {
            "revision": revision,
            "target": target,
            "version": version,
            "compiler": compiler,
            "lock_sha256": sha256(RUNNER / "Cargo.lock"),
            "binary_sha256": sha256(binary),
        }
        require(
            native_header(binary, target),
            "architecture",
            "build the executable for this target CPU and operating system",
        )
        if target.endswith("-linux-musl"):
            require(
                standalone_elf(output("readelf", "-W", "-l", "-d", binary)),
                "linkage",
                "build with the static musl target and the Rust linker",
            )
        if os.name == "nt":
            # The worker image installer requires Unix. Offer a standalone executable here.
            restored = bundle / "harness.exe"
            shutil.copyfile(binary, restored)
        else:
            pin, digest = ci_runner.stage(revision, binary, bundle)
            info.update(runner_fingerprint=pin, archive_sha256=digest)
            (bundle / "pins.toml").write_text(
                f'[harness]\nrunner_rev = "{revision}"\n\n[ci]\n'
                f'runner_fingerprint = "{pin}"\nrunner_archive = "file:{digest}"\n'
            )
            root = work / "verify"
            root.mkdir()
            subprocess.run(
                [
                    sys.executable,
                    "-I",
                    "-B",
                    ci_runner.__file__,
                    revision,
                    pin,
                    root,
                    "file:" + digest,
                ],
                env={**os.environ, "HARNESS_RUNNER_DIR": str(bundle)},
                timeout=20,
                check=True,
            )
            restored = root / "bin/harness"
        require(
            sha256(restored) == info["binary_sha256"],
            "digest",
            "rebuild in a clean folder",
        )
        require(
            output(restored, "--version")
            == f"harness {version} (build revision {revision})",
            "revision",
            "rebuild the runner in this checkout",
        )
        with tempfile.TemporaryDirectory() as outside:
            report = subprocess.check_output(
                [restored, "doctor"], cwd=outside, timeout=20, text=True
            )
            require(
                doctor_ok(report, version), "doctor", "check Git and the native runner"
            )
        (bundle / "manifest.json").write_text(
            json.dumps(info, sort_keys=True, indent=2) + "\n"
        )
        sums = "".join(
            f"{sha256(path)}  {path.name}\n" for path in sorted(bundle.iterdir())
        )
        (bundle / "SHA256SUMS").write_text(sums, newline="\n")
        destination.mkdir()
        for path in sorted(bundle.iterdir()):
            path.rename(destination / path.name)
        print(sums, end="")


if __name__ == "__main__":
    if len(sys.argv) != 5:
        raise SystemExit("runner-usage: expected REV TARGET BINARY NEW_DIRECTORY")
    try:
        package(
            sys.argv[1],
            sys.argv[2],
            Path(sys.argv[3]).absolute(),
            Path(sys.argv[4]).absolute(),
        )
    except (OSError, ValueError, subprocess.SubprocessError, ci_runner.ImageError):
        sys.exit(
            "runner-bundle: verification failed\nhelp: check the build and worker tools"
        )
