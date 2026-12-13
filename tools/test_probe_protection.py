"""Replay GitHub settings at the command boundary. No network or token."""

import json
import os
import selectors
import subprocess
import sys
import unittest
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

if __package__:
    from . import probe_protection as probe
else:
    import probe_protection as probe

TIP = "a" * 64
TARGET = ["team/example", "release/main", TIP]
CLASSIC = {
    "requiresStatusChecks": True,
    "requiredStatusCheckContexts": ["required"],
    "requiresStrictStatusChecks": False,
    "requiresApprovingReviews": True,
    "requiresCodeOwnerReviews": True,
    "dismissesStaleReviews": True,
    "isAdminEnforced": False,
}


def status_rule(*contexts, strict=True):
    return {
        "type": "required_status_checks",
        "parameters": {
            "strict_required_status_checks_policy": strict,
            "required_status_checks": [{"context": name} for name in contexts],
        },
    }


def review_rule(*, dismiss):
    return {
        "type": "pull_request",
        "parameters": {
            "require_code_owner_review": True,
            "dismiss_stale_reviews_on_push": dismiss,
        },
    }


def branch(rule=CLASSIC, **changes):
    reference = {
        "name": TARGET[1],
        "target": {"oid": TIP},
        "branchProtectionRule": rule,
    }
    repository = {
        "id": "repo-id",
        "nameWithOwner": TARGET[0],
        "defaultBranchRef": reference,
    }
    return {"data": {"repository": dict(repository, **changes)}}


# The output belongs to the next call. Record the command before each response.
GITHUB_CLI = r"""#!/bin/sh
set -eu
cd "$HOME"
test -f response1 || exit 1
for i in 1 2 3 4 5; do
    test -f "call$i" && continue
    printf '%s\0' gh "$@" > "call$i"
    if test -n "${UNRELATED_MARKER:-}"; then
        printf 'unexpected environment' > leak
    fi
    if test -f "failure$i"; then
        printf 'private failure' >&2
        /bin/cat "response$i"
        exit 1
    fi
    exec /bin/cat "response$i"
done
exit 1
"""


class ProtectionTest(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        self.executable = self.home / "gh"
        self.executable.write_text(GITHUB_CLI)
        self.executable.chmod(0o700)
        self.environment = {
            "PATH": folder.name,
            "HOME": folder.name,
            "UNRELATED_MARKER": "private",
        }

    def prepare(self, records):
        for path in self.home.glob("call*"):
            path.unlink()
        for index, record in enumerate(records, start=1):
            (self.home / f"response{index}").write_bytes(record)

    def replay(self, expected, *records, target=TARGET):
        self.prepare(records)
        output = StringIO()
        with (
            patch.dict(os.environ, self.environment, clear=True),
            redirect_stdout(output),
            redirect_stderr(output),
        ):
            result = probe.main(target)
        text = output.getvalue()
        self.assertEqual(result, expected, text)
        self.assertNotIn("private", text)
        commands = [
            path.read_text().split("\0")[:-1]
            for path in sorted(self.home.glob("call*"))
        ]
        return text, commands

    def snapshot(self, expected, info, pages=b"[[]]"):
        return self.replay(expected, info, pages, pages, info)

    def observe(self, expected, classic=CLASSIC, rules=None):
        info = json.dumps(branch(classic)).encode()
        pages = json.dumps([[]] if rules is None else rules).encode()
        return self.snapshot(expected, info, pages)

    def test_limit_the_child_environment(self):
        self.observe(0)
        self.assertFalse((self.home / "leak").exists())

    def test_handle_extra_arguments_without_echoing_them(self):
        text, commands = self.replay(2, target=[*TARGET, "private"])
        self.assertEqual(commands, [])
        self.assertIn("(protection-usage)", text)
        self.assertIn("help:", text)

    def test_run_the_documented_command(self):
        root = Path(__file__).resolve().parents[1]
        guide = (root / "docs/guide/README.md").read_text()
        section = guide.split("### Inspect GitHub merge settings", 1)[1]
        command = section.split("```sh\n", 1)[1].split("\n   ```", 1)[0].strip()
        self.assertEqual(
            command,
            'python3 -B tools/probe_protection.py "$repository" "$branch" "$tip"',
        )
        info = json.dumps(branch()).encode()
        self.prepare((info, b"[[]]", b"[[]]", info))
        (self.home / "python3").symlink_to(sys.executable)
        environment = dict(
            self.environment, repository=TARGET[0], branch=TARGET[1], tip=TIP
        )
        result = subprocess.run(
            ["/bin/sh", "-c", command],
            cwd=root,
            check=False,
            env=environment,
            stdin=subprocess.DEVNULL,
            text=True,
            capture_output=True,
            timeout=12,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, "")
        self.assertEqual(
            result.stdout,
            "Settings only. Verify enforcement separately.\n"
            "required check: classic\n"
            "code owner review: classic\n"
            "dismiss stale reviews: classic\n"
            "strict checks: off\n"
            "classic isAdminEnforced: false\n",
        )

    def test_require_the_named_check(self):
        text, _ = self.observe(0)
        self.assertIn("required check: classic", text)
        text, _ = self.observe(
            1, dict(CLASSIC, requiredStatusCheckContexts=["required-other"])
        )
        self.assertIn("required check: missing", text)

    def test_require_enabled_checks(self):
        text, _ = self.observe(1, dict(CLASSIC, requiresStatusChecks=False))
        self.assertIn("required check: missing", text)

    def test_disabled_reviews_cannot_supply_review_controls(self):
        text, _ = self.observe(1, dict(CLASSIC, requiresApprovingReviews=False))
        self.assertIn("code owner review: missing", text)
        self.assertIn("dismiss stale reviews: missing", text)

    def test_report_either_review_gap(self):
        for key, label in [
            ("requiresCodeOwnerReviews", "code owner review"),
            ("dismissesStaleReviews", "dismiss stale reviews"),
        ]:
            with self.subTest(key=key):
                text, _ = self.observe(1, dict(CLASSIC, **{key: False}))
                self.assertIn(label + ": missing", text)

    def test_check_both_sources_and_all_pages(self):
        check = status_rule("required")
        owner = review_rule(dismiss=False)
        text, _ = self.observe(
            0, dict(CLASSIC, requiresCodeOwnerReviews=False), [[owner], [check]]
        )
        self.assertIn("required check: classic + rulesets", text)
        self.assertIn("code owner review: rulesets", text)
        self.assertIn("dismiss stale reviews: classic", text)
        self.assertIn("strict checks: rulesets", text)

    def test_only_read_the_named_target_on_github(self):
        _, commands = self.observe(0)
        self.assertEqual(len(commands), 4)
        for command in commands:
            self.assertEqual(
                tuple(command[:4]), ("gh", "api", "--hostname", "github.com")
            )
        self.assertEqual(commands[0][4], "graphql")
        self.assertIn("owner=team", commands[0])
        self.assertIn("repo=example", commands[0])
        self.assertTrue(any(value.startswith("query=query(") for value in commands[0]))
        self.assertEqual(tuple(commands[1][4:6]), ("--method", "GET"))
        self.assertEqual(commands[0], commands[3])
        self.assertEqual(commands[1], commands[2])
        self.assertIn("repos/team/example/rules/branches/release%2Fmain", commands[1])
        self.assertIn("--paginate", commands[1])
        self.assertIn("--slurp", commands[1])

    def test_require_the_same_snapshot_twice(self):
        info = json.dumps(branch()).encode()
        other = json.dumps(branch(id="other")).encode()
        for change in (
            other,
            json.dumps(branch(dict(CLASSIC, isAdminEnforced=True))).encode(),
        ):
            with self.subTest(change=change):
                text, _ = self.replay(2, info, b"[[]]", b"[[]]", change)
                self.assertIn("changed", text)

    def test_reject_a_change_to_the_active_rules(self):
        info = json.dumps(branch()).encode()
        text, _ = self.replay(2, info, b"[[]]", b'[[{"type":"creation"}]]', info)
        self.assertIn("changed", text)

    def test_reject_incomplete_evidence(self):
        for response in (
            b'{"errors":[{"message":"private"}]}',
            b"not json",
            b'{"data":null}',
            b'{"data":{},"data":null}',
        ):
            with self.subTest(response=response):
                text, _ = self.replay(2, response)
                self.assertIn("help:", text)

    def test_check_each_review_field_type_even_when_reviews_are_off(self):
        for key in (
            "requiresApprovingReviews",
            "requiresCodeOwnerReviews",
            "dismissesStaleReviews",
            "isAdminEnforced",
            "requiresStatusChecks",
            "requiresStrictStatusChecks",
        ):
            with self.subTest(key=key):
                text, _ = self.observe(
                    2, dict(CLASSIC, requiresApprovingReviews=False) | {key: 1}
                )
                self.assertIn("help:", text)

    def test_reject_an_incomplete_page(self):
        for pages in (
            [],
            [{}],
            [[], None],
            [[{"type": "pull_request", "parameters": {}}]],
            [
                [
                    {
                        "type": "required_status_checks",
                        "parameters": {
                            "required_status_checks": [{"context": "required"}, {}],
                            "strict_required_status_checks_policy": True,
                        },
                    }
                ]
            ],
        ):
            with self.subTest(pages=pages):
                text, _ = self.observe(2, rules=pages)
                self.assertIn("help:", text)

    def test_reject_an_invalid_target_before_reading(self):
        for i, value in [
            (0, "team/.."),
            (0, "team/example?"),
            (1, ".."),
            (1, "x//y"),
            (2, TIP[:10]),
        ]:
            target = TARGET.copy()
            target[i] = value
            with self.subTest(i=i):
                text, calls = self.replay(2, target=target)
                self.assertEqual(calls, [])
                self.assertIn("help:", text)

    def test_require_the_reviewed_repository_branch_and_tip(self):
        for index, wrong in enumerate(["team/other", "other", "1" * 64]):
            target = TARGET.copy()
            target[index] = wrong
            with self.subTest(index=index):
                info = json.dumps(branch()).encode()
                text, requests = self.replay(
                    2, info, b"[[]]", b"[[]]", info, target=target
                )
                self.assertIn("different repository", text)
                self.assertEqual(len(requests), 1)

    def test_missing_classic_rule_is_inconclusive_for_absent_controls(self):
        text, _ = self.observe(2, None)
        self.assertIn("code owner review: unknown", text)
        self.assertIn("help:", text)

    def test_rulesets_can_supply_all_three_controls(self):
        reviews = review_rule(dismiss=True)
        status = status_rule("required", strict=False)
        text, _ = self.observe(0, None, [[status, reviews]])
        for label in ["code owner review", "dismiss stale reviews", "required check"]:
            self.assertIn(label + ": rulesets", text)
        self.assertIn("classic isAdminEnforced: unknown", text)

    def test_report_context_without_making_it_a_gate(self):
        text, _ = self.observe(0)
        self.assertIn("classic isAdminEnforced: false", text)
        self.assertIn("strict checks: off", text)
        text, _ = self.observe(
            0, dict(CLASSIC, isAdminEnforced=True, requiresStrictStatusChecks=True)
        )
        self.assertIn("classic isAdminEnforced: true", text)
        self.assertIn("strict checks: classic", text)

    def test_reject_partial_data_with_graphql_errors(self):
        info = branch() | {"errors": [{"message": "private"}]}
        packet = json.dumps(info).encode()
        text, _ = self.snapshot(2, packet)
        self.assertIn("help:", text)

    def test_reject_duplicate_keys_even_if_the_last_value_passes(self):
        info = (
            json.dumps(branch())
            .replace(
                '"requiresStatusChecks": true',
                '"requiresStatusChecks": false, "requiresStatusChecks": true',
            )
            .encode()
        )
        text, _ = self.snapshot(2, info)
        self.assertIn("help:", text)

    def test_reject_non_json_numbers(self):
        info = json.dumps(branch() | {"extra": float("inf")}).encode()
        text, _ = self.snapshot(2, info)
        self.assertIn("help:", text)

    def test_never_use_a_partial_read(self):
        info = json.dumps(branch()).encode()
        (self.home / "failure4").touch()
        text, _ = self.snapshot(2, info)
        self.assertIn("(protection-read)", text)
        self.assertNotIn("required check: classic", text)

    def test_missing_cli(self):
        self.executable.unlink()
        text, _ = self.replay(2)
        self.assertIn("(protection-read)", text)
        self.assertIn("help:", text)

    def test_limit_the_wait_for_a_response(self):
        waits = []

        def unavailable(_selector, timeout):
            waits.append(timeout)
            return []

        with patch.object(selectors.DefaultSelector, "select", unavailable):
            text, _ = self.replay(2, b"")
        self.assertEqual(probe.READ_SECONDS, 10)
        self.assertEqual(len(waits), 1)
        self.assertGreater(waits[0], 0)
        self.assertLessEqual(waits[0], 10)
        self.assertIn("(protection-time)", text)
        self.assertIn("help:", text)

    def test_ignore_unrelated_rules_and_context_names(self):
        status = status_rule("private-required")
        classic = dict(
            CLASSIC, requiresStatusChecks=False, requiredStatusCheckContexts=None
        )
        text, _ = self.observe(1, classic, [[{"type": "creation"}, status]])
        self.assertIn("required check: missing", text)
        self.assertIn("strict checks: rulesets", text)

    def test_empty_status_list_cannot_supply_a_strict_check(self):
        status = status_rule()
        text, _ = self.observe(0, rules=[[status]])
        self.assertIn("strict checks: off", text)

    def test_reject_invalid_types_on_the_second_read(self):
        info = json.dumps(branch()).encode()
        changed = json.dumps(branch(dict(CLASSIC, requiresApprovingReviews=1))).encode()
        text, _ = self.replay(2, info, b"[[]]", b"[[]]", changed)
        self.assertIn("changed", text)

    def test_limit_complete_responses_to_two_mibibytes(self):
        info = json.dumps(branch()).encode()
        limit = 2 * 1024 * 1024
        self.snapshot(0, info.ljust(limit))
        text, _ = self.snapshot(2, info.ljust(limit + 1))
        self.assertIn("exceeds 2 MiB", text)

    def test_require_the_repository_id(self):
        for value in (None, "", 12):
            with self.subTest(value=value):
                info = json.dumps(branch(id=value)).encode()
                text, _ = self.snapshot(2, info)
                self.assertIn("help:", text)

    def test_validate_the_whole_context_list(self):
        for value in (None, "", " ", 12):
            with self.subTest(value=value):
                text, _ = self.observe(
                    2, dict(CLASSIC, requiredStatusCheckContexts=["required", value])
                )
                self.assertIn("help:", text)

    def test_find_the_required_check_after_another_context(self):
        text, _ = self.observe(
            0, dict(CLASSIC, requiredStatusCheckContexts=["private", "required"])
        )
        self.assertIn("required check: classic", text)

    def test_incomplete_rule_names_are_inconclusive(self):
        for kind in ("pull_request ", "", " pull_request"):
            with self.subTest(kind=kind):
                text, _ = self.observe(2, rules=[[{"type": kind}]])
                self.assertIn("help:", text)
