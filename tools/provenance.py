"""Check a declared release with a trusted GitHub CLI and offline roots."""

import hashlib
import json
import os
import re
import stat
import subprocess
import tempfile
from dataclasses import astuple, dataclass
from datetime import datetime, timezone
from pathlib import Path

if __package__:
    from .bounded_output import read_output
    from .build_reports import check_revisions, require, write_report
else:
    from bounded_output import read_output
    from build_reports import check_revisions, require, write_report

PREDICATE = "https://slsa.dev/provenance/v1"


@dataclass(frozen=True)
class Checklist:
    """Producer and platform requirements assessed outside the release build."""

    appropriate: bool
    consistent: bool
    distributed: bool
    hygiene: bool
    exists: bool
    authentic: bool
    hosted: bool
    unforgeable: bool
    isolated: bool


def level(check):
    require(type(check) is Checklist)
    values = astuple(check)
    require(all(type(answer) is bool for answer in values))
    if not all(values[:5]):
        return 0
    if not all(values[5:7]):
        return 1
    return 3 if all(values[7:]) else 2


@dataclass(frozen=True)
class Verifier:
    gh: Path
    roots: Path
    repository: str
    workflow: str


@dataclass(frozen=True)
class Artifact:
    label: str
    revision: str
    ref: str
    path: Path
    bundle: Path
    checklist: Checklist


@dataclass(frozen=True)
class Legacy:
    """Historical release known to predate attestations."""

    label: str
    revision: str


def _copy(path, target, maximum):
    digest = hashlib.sha256()
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as source, target.open("xb") as dest:
        info = os.fstat(fd)
        require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= maximum)
        while chunk := source.read(1024 * 1024):
            require(dest.tell() + len(chunk) <= info.st_size)
            digest.update(chunk)
            dest.write(chunk)
        require(dest.tell() == info.st_size)
    return digest.hexdigest()


def _fields(entries):
    require(len(entries) == len(dict(entries)))
    return dict(entries)


def _ref(text):
    return (
        isinstance(text, str)
        and re.fullmatch(r"refs/(?:heads|tags)/[a-zA-Z0-9._+/-]+", text)
        and ".." not in text
        and not text.endswith(".")
        and all(part and not part.startswith(".") and not part.endswith(".lock")
                for part in text.split("/"))
    )


def _identity(cert, tool, artifact):
    require(cert["sourceRepositoryURI"] == "https://github.com/" + tool.repository)
    uri = cert["buildSignerURI"]
    require(isinstance(uri, str))
    signer, separator, ref = uri.partition("@")
    require(separator and _ref(ref))
    require(re.fullmatch(
        r"https://github\.com/[A-Za-z0-9_-]+/[A-Za-z0-9_.-]+/\.github/workflows/"
        r"[a-zA-Z0-9_.-]+\.ya?ml", signer,
    ))
    digest = cert["sourceRepositoryDigest"]
    require(isinstance(digest, str) and len(digest) == len(artifact.revision))
    require(re.fullmatch(r"[a-f0-9]{40}(?:[a-f0-9]{24})?", digest))
    require(_ref(cert["sourceRepositoryRef"]))
    return (
        signer == "https://github.com/" + tool.workflow
        and cert["sourceRepositoryRef"] == artifact.ref
        and digest == artifact.revision
    )


def _matches(raw, tool, artifact, digest):
    replies = json.loads(raw, object_pairs_hook=_fields)
    require(isinstance(replies, list) and replies)
    answers = set()
    for reply in replies:
        checked = reply["verificationResult"]
        cert = checked["signature"]["certificate"]
        statement = checked["statement"]
        require(statement["predicateType"] == PREDICATE)
        subjects = statement["subject"]
        names = [entry["name"] for entry in subjects]
        require(names.count(artifact.path.name) == 1)
        subject = subjects[names.index(artifact.path.name)]
        require(subject["digest"]["sha256"] == digest)
        answers.add(_identity(cert, tool, artifact))
    require(len(answers) == 1)
    return answers.pop()


def _verified(tool, artifact, room):
    digest = _copy(artifact.path, room / "subject", 4 << 30)
    require(artifact.bundle.suffix in (".json", ".jsonl"))
    bundle = room / ("bundle" + artifact.bundle.suffix)
    _copy(artifact.bundle, bundle, 64 << 20)
    _copy(tool.roots, room / "roots.jsonl", 8 << 20)
    command = [
        str(tool.gh), "attestation", "verify", str(room / "subject"),
        "--repo", tool.repository, "--bundle", str(bundle),
        "--custom-trusted-root", str(room / "roots.jsonl"),
        "--predicate-type", PREDICATE, "--format", "json",
    ]
    expected = [
        "--source-ref", artifact.ref, "--source-digest", artifact.revision,
        "--signer-workflow", tool.workflow,
    ]
    env = {"GH_CONFIG_DIR": str(room), "GH_NO_UPDATE_NOTIFIER": "1"}
    try:
        raw = read_output(command + expected, 8 << 20, 60, environment=env)
    except subprocess.CalledProcessError as error:
        if error.returncode != 1:
            raise
        # A generic failure is not proof of a mismatch. A separately
        # authenticated certificate can establish a negative result only.
        raw = read_output(command, 8 << 20, 60, environment=env)
        require(not _matches(raw, tool, artifact, digest))
        return "rejected"
    require(_matches(raw, tool, artifact, digest))
    return "verified"


def verify(tool, artifact):
    require(_ref(artifact.ref))
    require(re.fullmatch(r"[a-zA-Z0-9._+-]+", artifact.path.name))
    with tempfile.TemporaryDirectory() as folder:
        return _verified(tool, artifact, Path(folder))


def _entry(tool, item, head):
    if type(item) is Legacy:
        require(item.revision != head)
        return {"state": "legacy"}
    require(type(item) is Artifact)
    result = verify(tool, item)
    if result == "rejected":
        return {"state": "rejected"}
    require(result == "verified")
    return {"state": result, "level": level(item.checklist)}


def export(folder, tool, head, bases, labels, releases):
    """Call releases under the publication lock. Never read policy from the build."""

    def prepare():
        check_revisions(head, bases)
        require(type(tool) is Verifier and tool.gh.is_absolute())
        require(re.fullmatch(r"[a-zA-Z0-9_-]+/[a-zA-Z0-9_.-]+", tool.repository))
        require(re.fullmatch(
            re.escape(tool.repository) + r"/\.github/workflows/[a-zA-Z0-9_.-]+\.ya?ml",
            tool.workflow,
        ))
        require(0 < len(labels) <= 8192 and len(labels) == len(set(labels)))
        require(all(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._+-]{0,127}", s) for s in labels))
        revisions = list(dict.fromkeys([head, *sorted(bases)]))
        pending = {(label, rev) for label in labels for rev in revisions}
        names = set()
        items = []
        for item in releases():
            key = (item.label, item.revision)
            require(key in pending)
            pending.remove(key)
            if type(item) is Artifact:
                name = (item.revision, item.path.name)
                require(name not in names)
                names.add(name)
            items.append(dict(label=item.label, revision=item.revision, **_entry(tool, item, head)))
        require(not pending)
        return {
            "format": 1, "producer": "gh-provenance/1", "complete": True,
            "head": head, "bases": sorted(bases),
            "date": datetime.now(timezone.utc).date().isoformat(),
            "artifacts": sorted(items, key=lambda x: (x["label"], x["revision"])),
        }

    write_report(folder, "provenance", prepare)
