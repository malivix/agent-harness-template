"""Exercise the native metadata reader without package installation or network."""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path

if __package__:
    from . import licence_report as report
else:
    import licence_report as report


class Metadata(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def source(self, registry, filename, data, name="ink", version="1.2.3"):
        path = self.root / filename
        path.parent.mkdir(exist_ok=True, parents=True)
        path.write_text(data)
        return {
            "registry": registry,
            "name": name,
            "version": version,
            "file": filename,
            "source": report.SOURCES[registry],
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        }

    def test_native_fields(self):
        rows = [
            self.source(
                "cargo",
                "ink/Cargo.toml",
                '[package]\nname="ink"\nversion="1.2.3"\nlicense="MIT"',
            ),
            self.source(
                "npm",
                "node_modules/ink/package.json",
                '{"name":"ink","version":"1.2.3","license":"MIT"}',
            ),
            self.source(
                "pypi",
                "ink-1.2.3.dist-info/METADATA",
                "Metadata-Version: 2.4\nName: InK\nVersion: 1.2.3\nLicense-Expression: MIT\n\n",
            ),
            self.source(
                "golang",
                "module.spdx.json",
                json.dumps(
                    {
                        "spdxVersion": "SPDX-2.3",
                        "packages": [
                            {
                                "name": "example.org/ink",
                                "versionInfo": "v1.2.3",
                                "licenseDeclared": "MIT",
                                "externalRefs": [
                                    {
                                        "referenceCategory": "PACKAGE-MANAGER",
                                        "referenceType": "purl",
                                        "referenceLocator": "pkg:golang/example.org/ink@v1.2.3",
                                    }
                                ],
                            }
                        ],
                    }
                ),
                "example.org/ink",
                "v1.2.3",
            ),
        ]
        for row in rows:
            self.assertEqual(report.read_package(self.root, row)["expression"], "MIT")
            for key, value in [
                ("name", "other"),
                ("version", "2.0.0"),
                ("sha256", "0" * 64),
            ]:
                with self.assertRaises(ValueError):
                    report.read_package(self.root, row | {key: value})

    def test_ambiguous_or_unrelated_sources_fail(self):
        bad = [
            self.source(
                "pypi",
                "ink.dist-info/METADATA",
                "Name: ink\nVersion: 1.2.3\nLicense: MIT\n\n",
            ),
            self.source(
                "golang",
                "go.mod",
                "module example.org/ink\n// SPDX-License-Identifier: MIT",
            ),
            self.source(
                "npm",
                "node_modules/ink/package.json",
                '{"name":"ink","version":"1.2.3","license":"MIT","license":"ISC"}',
            ),
            self.source(
                "cargo",
                "Cargo.toml",
                '[package]\nname="ink"\nversion="1.2.3"\nlicense="LicenseRef-Local"',
            ),
        ]
        for row in bad:
            with self.assertRaises(ValueError):
                report.read_package(self.root, row)

    def test_path_cannot_escape_the_store(self):
        info = self.source(
            "npm",
            "node_modules/ink/package.json",
            '{"name":"ink","version":"1.2.3","license":"ISC"}',
        )
        (self.root / "other").mkdir()
        (self.root / "other/node_modules").symlink_to(self.root / "node_modules")
        for path in [
            "../" + self.root.name + "/" + info["file"],
            str(self.root / info["file"]),
            "other/" + info["file"],
        ]:
            with self.assertRaises(ValueError):
                report.read_package(self.root, info | {"file": path})

    def test_policy_is_required_and_only_plain_ids_are_supported(self):
        self.assertEqual(
            report.policy({"licence_allow": ["MIT", "Apache-2.0"]}),
            ["Apache-2.0", "MIT"],
        )
        for terms in [
            [],
            ["MIT", "MIT"],
            ["MIT OR GPL-3.0-only"],
            ["LicenseRef-Other"],
        ]:
            with self.assertRaises(ValueError):
                report.policy({"licence_allow": terms})

    def test_graph_uses_generated_names_and_no_project_code(self):
        packages = [
            {
                "registry": "cargo",
                "name": "ink",
                "version": "1.2.3",
                "expression": "GPL-3.0-only",
                "source": "https://index.crates.io/",
            }
        ]
        report.graph(self.root, packages, ["MIT"], "2026-12-29", "revision")
        key = report.digest(
            "2026-12-29\nrevision\n"
            + report.digest("MIT")
            + "\ncargo/ink@1.2.3\nhttps://index.crates.io/\nGPL-3.0-only"
        )
        self.assertIn("pkg-" + key, (self.root / "Cargo.toml").read_text())
        self.assertEqual(len(list(self.root.rglob("lib.rs"))), 2)
        for file in self.root.rglob("lib.rs"):
            self.assertEqual(file.read_text(), "")

    def test_a_partial_export_cannot_replace_the_last_report(self):
        target = self.root / "licences.json"
        target.write_text("before")
        with self.assertRaises(ValueError):
            report.publish(self.root, {"complete": False})
        self.assertEqual(target.read_text(), "before")

    def test_the_tool_runs_with_its_own_settings(self):
        env = report.isolated(self.root)
        for field in (
            "HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
            "XDG_CONFIG_HOME",
            "CARGO_HOME",
            "GIT_CONFIG_GLOBAL",
        ):
            self.assertTrue(Path(env[field]).is_relative_to(self.root))
        self.assertNotIn("SSH_AUTH_SOCK", env)
        self.assertEqual(env["CARGO_NET_OFFLINE"], "true")

    def test_only_a_trusted_public_origin_matches(self):
        item = self.source(
            "cargo",
            "ink/Cargo.toml",
            '[package]\nname="ink"\nversion="1.2.3"\nlicense="MIT"',
        )
        with self.assertRaises(ValueError):
            report.read_package(
                self.root, {k: v for k, v in item.items() if k != "source"}
            )
        with self.assertRaises(ValueError):
            report.read_package(self.root, item | {"source": "https://other.invalid"})
        public = item | {"source": "https://index.crates.io/"}
        self.assertEqual(
            report.read_package(self.root, public)["source"], public["source"]
        )

    def test_legacy_and_conflicting_python_metadata_do_not_supply_a_decision(self):
        data = "Name: ink\nVersion: 1.2.3\nLicense-Expression: MIT\n"
        for text in [
            "Metadata-Version: 2.3\n" + data,
            "Metadata-Version: 2.4\nLicense: ISC\n" + data,
        ]:
            with self.assertRaises(ValueError):
                report.python_record(text)

    def test_one_unrecognized_expression_does_not_hide_a_supported_package(self):
        good = {
            "registry": "cargo",
            "name": "ink",
            "version": "1.2.3",
            "expression": "GPL-3.0-only",
            "source": "https://index.crates.io/",
        }
        bad = good | {"name": "paper", "expression": "NoSuchIdentifier-1.0"}
        try:
            result = report.evaluate(
                [good, bad], ["MIT"], "2026-12-29", "revision", report.installed_tools()
            )
        except ValueError as exc:
            self.fail(f"the other package was lost: {exc}")
        self.assertEqual(result["packages"], [good])
        self.assertEqual(result["code"], 4)

    def test_summary_counts_only_published_packages(self):
        from unittest.mock import patch

        row = self.source(
            "cargo",
            "ink/Cargo.toml",
            '[package]\nname="ink"\nversion="1.2.3"\nlicense="MIT"',
        )
        index = self.root / "index.json"
        index.write_text(json.dumps([row, row | {"name": "elm"}]))
        with (
            patch.object(
                report,
                "checked",
                side_effect=[
                    str(Path.cwd()),
                    str(self.root),
                    "head",
                    "base",
                    "licence_allow = ['MIT']",
                    "head",
                ],
            ),
            patch.object(report, "installed_tools"),
            patch.object(report, "read_package", side_effect=lambda root, item: item),
            patch.object(
                report, "evaluate", return_value={"packages": [row], "complete": True}
            ),
            patch("builtins.print") as printed,
        ):
            report.prepare(index, "base")
            printed.assert_called_once_with(
                "Recorded 1 package expression, 1 unavailable"
            )
