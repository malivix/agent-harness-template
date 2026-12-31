"""Only inert, synthetic observations of changes outside a project."""

import hashlib
import json
import unittest
from dataclasses import replace
from datetime import datetime

if __package__:
    from . import refresh
else:
    import refresh

R = "a" * 40
K = "registry.example.org/core/data/demo_row"


def item(name="sample"):
    return {
        "address": "demo_row." + name,
        "name": name,
        "provider_name": K.rsplit("/", 1)[0],
        "type": "demo_row",
        "mode": "managed",
    }


def change(after):
    return item() | {
        "change": {
            "actions": ["update" if after is not None else "delete"],
            "before": {"amount": "private-value"},
            "after": after,
            "after_unknown": {},
        }
    }


def job(*effects, **flags):
    obj = {
        "format_version": "1.2",
        "terraform_version": "1.12.2",
        "complete": True,
        "errored": False,
        "timestamp": "2026-04-25T10:00:00Z",
        "configuration": {"root_module": {}},
        "planned_values": {"root_module": {}},
        "resource_drift": effects,
    }
    raw = json.dumps(obj | flags).encode()
    return refresh.Sample(
        R,
        "store",
        ["local"],
        raw,
        "full-refresh",
        1800000000,
        refresh.Inventory(
            R,
            "store",
            ("local",),
            hashlib.sha256(raw).hexdigest(),
            int(datetime.fromisoformat(obj["timestamp"]).timestamp()),
            1800000000,
            True,
            (),
        ),
    )


def extras(sample, *items):
    return replace(sample, unmanaged=replace(sample.unmanaged, extras=items))


class Refresh(unittest.TestCase):
    def test_removed_changed_and_unmanaged_keep_distinct_identities(self):
        for entry, label in [
            (change(None), "removed"),
            (change({"amount": 2}), "changed"),
        ]:
            sample = extras(job(entry), item("extra"))
            report = refresh.observe(sample)
            self.assertTrue(report["listed"])
            self.assertEqual(len(report["changes"]), 2)
            self.assertTrue(report["changes"][0].startswith(f"{label}:{K}:"))
            self.assertTrue(report["changes"][1].startswith(f"unmanaged:{K}:"))
            if label == "changed":
                self.assertIn(hashlib.sha256(b"amount").hexdigest(), str(report))
            for private in ["amount", "extra", "sample", "private-value"]:
                self.assertNotIn(private, str(report))

    def test_unavailable_inventory_cannot_be_zero(self):
        result = refresh.observe(replace(job(change(None)), unmanaged=None))
        self.assertFalse(result["listed"])
        self.assertEqual(len(result["changes"]), 1)

    def test_only_a_matching_external_ticket_counts(self):
        sample = job(change(None), ticket=True)
        result = refresh.observe(sample)
        (key,) = result["changes"]
        self.assertTrue(key.startswith("removed:"))
        ticket = refresh.Ticket(R, "store", refresh.source_digest(sample), key)
        attached = replace(sample, tickets=(ticket,))
        self.assertEqual(refresh.observe(attached)["changes"], ["ticketed-" + key])
        for bad in [
            replace(attached, step="other"),
            replace(attached, revision="b" * 40),
            extras(attached, item("other")),
            replace(attached, settings=["other"]),
            replace(attached, tickets=(replace(ticket, change=key + "1"),)),
        ]:
            self.assertEqual(refresh.observe(bad)["changes"][0], key)

    def test_unsupported_partial_and_ambiguous_evidence_is_rejected(self):
        for invalid in [
            job(change({"amount": "private-value"})),
            job(change(None), change(None)),
            job(complete=False),
            job(resource_changes=[change(None)]),
            job(timestamp="err"),
            job(resource_drift=None),
            job({}),
            job(change(None) | {"mode": "data"}),
            job(item() | {"change": {"actions": ["future"]}}),
            replace(job(), scope="partial"),
            replace(job(), until=1),
            extras(job(), item(), item()),
            extras(job(change(None)), item()),
        ]:
            with self.assertRaises(ValueError):
                refresh.observe(invalid)

    def test_json_type_changes_count(self):
        entry = change({"amount": True})
        entry["change"]["before"] = {"amount": 1}
        self.assertEqual(len(refresh.observe(job(entry))["changes"]), 1)

    def test_inventory_must_describe_this_complete_snapshot(self):
        sample = job(change(None))
        self.assertFalse(refresh.observe(replace(sample, unmanaged=()))["listed"])
        for attr, value in [
            ("complete", False),
            ("revision", "b" * 40),
            ("step", "elsewhere"),
            ("settings", ("other",)),
            ("refresh_sha256", "c" * 64),
            ("observed", 1),
            ("until", 1234),
        ]:
            bad = replace(sample.unmanaged, **{attr: value})
            report = refresh.observe(replace(sample, unmanaged=bad))
            self.assertFalse(report["listed"])
            self.assertEqual(len(report["changes"]), 1)

    def test_decimal_values_are_compared_exactly_even_beside_an_ignored_field(self):
        entry = change({"counter": 2, "amount": "decimal2"})
        entry["change"]["before"] = {"counter": 1, "amount": "decimal1"}
        sample = job(entry)
        doc = sample.document.replace(b'"decimal1"', b"1.00000000000000001").replace(
            b'"decimal2"', b"1.00000000000000002"
        )
        result = refresh.observe(replace(sample, document=doc))
        self.assertIn(hashlib.sha256(b"amount").hexdigest(), result["changes"][0])
