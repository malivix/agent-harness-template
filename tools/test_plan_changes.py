"""Destructive actions in inert example plans. No deployment commands."""

import hashlib
import json
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

if __package__:
    from . import plan_changes as plans
else:
    import plan_changes as plans

HEAD = "a" * 40
BASE = "b" * 40
PROVIDER = "registry.example.org/core/data"


def resource(*actions):
    return {
        "address": "demo_db.archive",
        "type": "demo_db",
        "name": "archive",
        "provider_name": PROVIDER,
        "mode": "managed",
        "change": {"actions": list(actions), "before": {"data": "private-value"}},
    }


def job(*changes, **fields):
    data = {
        "format_version": "1.2",
        "terraform_version": "1.12.2",
        "complete": True,
        "errored": False,
        "resource_changes": changes,
        "prior_state": {"values": {"root_module": {}}},
    }
    return plans.Plan(
        HEAD,
        "preview",
        ["region", "1.12.2", "state"],
        json.dumps(data | fields).encode(),
        "a" * 64,
        "full",
    )


class Changes(unittest.TestCase):
    def test_both_replacements_and_deletion_keep_the_identity(self):
        for actions, expected in [
            (("delete", "create"), "replace"),
            (("create", "delete"), "replace"),
            (("delete",), "delete"),
        ]:
            item = resource(*actions)
            key = plans.identity(item)
            record = plans.observe(job(item))
            self.assertEqual(
                record["changes"], [f"{expected}:{PROVIDER}/demo_db:{key}"]
            )
            self.assertNotIn("archive", str(record))
            self.assertNotIn("private-value", str(record))

    def test_only_a_separate_decision_for_this_exact_plan_counts(self):
        item = resource("delete")
        plan = job(item, approved=True)
        decision = plans.Approval(
            HEAD,
            "preview",
            hashlib.sha256(plan.document).hexdigest(),
            plans.identity(item),
            "delete",
        )

        def result(approvals):
            return plans.observe(replace(plan, approvals=approvals))["changes"][
                0
            ].split(":")[0]

        self.assertEqual(result(()), "delete")
        self.assertEqual(result((decision,)), "approved-delete")
        for field, value in [
            ("revision", BASE),
            ("step", "other"),
            ("plan_sha256", "c" * 64),
            ("item", "d" * 64),
            ("action", "replace"),
        ]:
            self.assertEqual(result((replace(decision, **{field: value}),)), "delete")

    def test_move_is_quiet_but_a_deposed_deletion_is_not(self):
        move = resource("no-op") | {"previous_address": "demo_db.source"}
        old = resource("delete") | {"deposed": "cafebabe"}
        self.assertNotEqual(plans.identity(old), plans.identity(move))
        prior = {"values": {"root_module": {"resources": [resource("no-op")]}}}
        self.assertEqual(plans.observe(job(move, prior_state=prior))["changes"], [])
        self.assertEqual(
            len(plans.observe(job(move, old, prior_state=prior))["changes"]), 1
        )

    def test_an_unknown_plan_or_missing_action_is_not_empty(self):
        item = resource("delete")
        for flags in [
            {"errored": True},
            {"complete": False},
            {"complete": 1},
            {"format_version": "2.0"},
            {"deferred_changes": [{}]},
            {"resource_changes": None},
        ]:
            with self.assertRaises(ValueError):
                plans.observe(job(item, **flags))
        for doc in [
            job(item, item),
            job(resource("future")),
            job({}),
            job(item | {"mode": "data"}),
            job(item | {"address": "other_db.archive"}),
            job(item | {"type": "other_db"}),
            job(item | {"provider_name": "../data"}),
        ]:
            with self.assertRaises(ValueError):
                plans.observe(doc)
        report = job(item)
        with self.assertRaises(ValueError):
            plans.observe(
                replace(report, document=b'{"complete":false,' + report.document[1:])
            )

    def test_failure_leaves_the_report_pending(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            current = job(resource("delete"))
            previous = replace(job(resource("no-op")), revision=BASE)
            plans.export(folder, HEAD, [BASE], lambda: [current, previous])
            saved = (folder / "plans.json").read_text()
            self.assertNotIn("private-value", saved)
            with self.assertRaises(ValueError):
                plans.export(
                    folder, HEAD, [BASE], lambda: [current, job(resource("unknown"))]
                )
            self.assertTrue((folder / "plans.pending").is_dir())

    def test_comparison_includes_both_the_prior_state_and_tool_version(self):
        item = resource("delete")
        first = plans.observe(job(item))["context_sha256"]
        for fields in [
            {"terraform_version": "1.12.3"},
            {
                "prior_state": {
                    "values": {"root_module": {"resources": [resource("no-op")]}}
                }
            },
        ]:
            self.assertNotEqual(
                first, plans.observe(job(item, **fields))["context_sha256"]
            )
        plan = job(item)
        self.assertNotEqual(
            first, plans.observe(replace(plan, state_sha256="b" * 64))["context_sha256"]
        )
        for fields in [{"scope": "targeted"}, {"state_sha256": "unknown"}]:
            with self.assertRaises(ValueError):
                plans.observe(replace(plan, **fields))

    def test_explicitly_empty_plan_is_distinct_from_missing_changes(self):
        data = {
            "format_version": "1.2",
            "terraform_version": "1.12.2",
            "complete": True,
            "errored": False,
            "applyable": False,
            "planned_values": {"root_module": {}},
            "configuration": {"root_module": {}},
        }
        empty = replace(job(), document=json.dumps(data).encode(), state_sha256="empty")
        self.assertEqual(plans.observe(empty)["changes"], [])
        with self.assertRaises(ValueError):
            plans.observe(
                replace(
                    empty, document=json.dumps(data | {"configuration": {}}).encode()
                )
            )

    def test_invalid_module_and_mode_are_never_silent(self):
        for item in [
            resource("read"),
            resource("delete")
            | {"address": "module..demo_db.archive", "module_address": "module."},
        ]:
            with self.assertRaises(ValueError):
                plans.observe(job(item))

    def test_move_compares_each_previous_value_at_its_original_address(self):
        old = resource("no-op") | {"index": 1, "address": "demo_db.archive[1]"}
        other = resource("no-op")
        moved = resource("delete", "create") | {
            "previous_address": old["address"],
            "name": "active",
            "address": "demo_db.active",
        }

        def snapshot(entry, value):
            data = dict(entry, values={"sample": value})
            del data["change"]
            data.pop("previous_address", None)
            return data

        def context(first, second, value):
            root = {"resources": [snapshot(first, value), snapshot(second, value)]}
            prior = {"values": {"root_module": root}}
            return plans.observe(job(first, second, prior_state=prior))[
                "context_sha256"
            ]

        original = context(other, old, "one")
        self.assertEqual(original, context(moved, other, "one"))
        self.assertNotEqual(original, context(moved, other, "two"))
        for previous in [other["address"], "", 1, "unknown", "demo_db.bad[-1]"]:
            with self.assertRaises(ValueError):
                context(moved | {"previous_address": previous}, other, "one")

    def test_a_move_requires_the_corresponding_prior_resource(self):
        item = resource("no-op") | {"previous_address": "demo_db.old"}
        with self.assertRaises(ValueError):
            plans.observe(job(item))
        for prior in [
            {"name": "archive"},
            dict(resource("no-op"), name="elsewhere"),
            dict(resource("no-op"), address="demo_db.other", name="other"),
        ]:
            with self.assertRaises(ValueError):
                plans.observe(
                    job(
                        item,
                        prior_state={"values": {"root_module": {"resources": [prior]}}},
                    )
                )

    def test_move_cannot_hide_a_duplicate_destination_in_prior_state(self):
        item = resource("no-op") | {"previous_address": "demo_db.old"}
        prior = {"values": {"root_module": {"resources": [item, item]}}}
        with self.assertRaises(ValueError):
            plans.observe(job(item, prior_state=prior))
