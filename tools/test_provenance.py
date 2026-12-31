"""Trusted release evidence. No network or live builds."""

import json
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

if __package__:
    from . import provenance as p
else:
    import provenance as p


HEAD = "a" * 40
BASE = "b" * 40
REPO = "synthetic-context/sample"
WORKFLOW = REPO + "/.github/workflows/build.yml"
REF = "refs/tags/v1"
ALL = p.Checklist(True, True, True, True, True, True, True, True, True)


class TestRelease(unittest.TestCase):
    def setUp(self):
        own = tempfile.TemporaryDirectory()
        self.addCleanup(own.cleanup)
        self.root = Path(own.name)
        self.artifact = self.root / "sample.zip"
        self.artifact.write_bytes(b"synthetic release")
        self.proof = self.root / "bundle.jsonl"
        self.proof.write_bytes(b"example")
        self.tool = p.Verifier(Path("/usr/bin/gh"), self.proof, REPO, WORKFLOW)

    def reports(self):
        return [
            p.Artifact("tool", oid, REF, self.artifact, self.proof, ALL)
            for oid in (HEAD, BASE)
        ]

    def export(self, reports):
        p.export(self.root, self.tool, HEAD, [BASE], ["tool"], lambda: reports)

    def test_isolation_requires_its_own_evidence(self):
        self.assertEqual(p.level(ALL), 3)
        for key in ("isolated", "unforgeable"):
            self.assertEqual(p.level(replace(ALL, **{key: False})), 2)
        for key in ("hosted", "authentic"):
            self.assertEqual(p.level(replace(ALL, **{key: False})), 1)
        for key in ("appropriate", "consistent", "distributed", "exists", "hygiene"):
            self.assertEqual(p.level(replace(ALL, **{key: False})), 0)
        with self.assertRaises(ValueError):
            p.level(replace(ALL, hosted="yes"))

    def test_failure_leaves_the_previous_report_unusable(self):
        with patch.object(p, "verify", return_value="verified"):
            self.export(self.reports())
        old = (self.root / "provenance.json").read_bytes()
        self.assertTrue(json.loads(old)["complete"])
        with patch.object(p, "verify", side_effect=InterruptedError):
            with self.assertRaises(InterruptedError):
                self.export(self.reports())
        self.assertTrue((self.root / "provenance.pending").exists())
        self.assertEqual((self.root / "provenance.json").read_bytes(), old)

    def test_no_partial_or_repeated_set(self):
        head, base = self.reports()
        with patch.object(p, "verify", return_value="verified"):
            for items in ([base], [head, base, base], [base, replace(head, label="other")]):
                with self.assertRaises(ValueError):
                    self.export(items)
                self.assertTrue((self.root / "provenance.pending").is_dir())


    def test_require_the_named_subject_and_the_exact_certificate(self):
        item = self.reports()[0]
        cert = {
            "sourceRepositoryURI": "https://github.com/" + REPO,
            "sourceRepositoryRef": REF,
            "sourceRepositoryDigest": HEAD,
            "buildSignerURI": "https://github.com/" + WORKFLOW + "@" + REF,
        }
        correct = {"name": item.path.name, "digest": {"sha256": "f" * 64}}
        others = [{"name": "another", "digest": {"sha256": "c" * 64}}]
        statement = {"predicateType": p.PREDICATE, "subject": others + [correct]}

        def matches():
            result = {"signature": {"certificate": cert}, "statement": statement}
            raw = json.dumps([{"verificationResult": result}])
            return p._matches(raw, self.tool, item, "f" * 64)

        self.assertTrue(matches())
        for field in ("buildSignerURI", "sourceRepositoryRef", "sourceRepositoryDigest"):
            original = cert[field]
            cert[field] = {
                "buildSignerURI": original.replace("build.yml", "other.yml"),
                "sourceRepositoryRef": "refs/tags/v2",
                "sourceRepositoryDigest": BASE,
            }[field]
            self.assertFalse(matches())
            cert[field] = original
        for wrong in (others, [correct, correct], [dict(correct, digest={"sha256": "0"*64})]):
            statement["subject"] = wrong
            with self.assertRaises(ValueError):
                matches()

    def test_an_earlier_release_can_predate_provenance(self):
        head, base = self.reports()
        with patch.object(p, "verify", return_value="verified"):
            self.export([head, p.Legacy("tool", BASE)])
            items = json.loads((self.root / "provenance.json").read_bytes())["artifacts"]
            self.assertEqual(items[1]["state"], "legacy")
            self.assertNotIn("level", items[1])
            with self.assertRaises(ValueError):
                self.export([p.Legacy("tool", HEAD), base])


    def test_incomplete_certificate_is_never_a_definite_rejection(self):
        item = self.reports()[0]
        cert = {
            "sourceRepositoryURI": "https://github.com/" + REPO,
            "sourceRepositoryRef": REF,
            "sourceRepositoryDigest": HEAD,
            "buildSignerURI": "https://github.com/" + WORKFLOW + "@" + REF,
        }
        subject = {"name": item.path.name, "digest": {"sha256": "f" * 64}}
        for field in ("buildSignerURI", "sourceRepositoryRef", "sourceRepositoryDigest"):
            for bad in (None, "", "@ref", False, "other"):
                result = {
                    "signature": {"certificate": dict(cert, **{field: bad})},
                    "statement": {"predicateType": p.PREDICATE, "subject": [subject]},
                }
                raw = json.dumps([{"verificationResult": result}])
                with self.assertRaises((ValueError, KeyError)):
                    p._matches(raw, self.tool, item, "f" * 64)
