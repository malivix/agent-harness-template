"""Only aggregates from declared local snapshots may leave the recorder."""
import json
import unittest

from tools.record_data_rows import snapshot

FIELDS = {"price": "integer", "code": "text", "zone": "text", "city": "text"}
RULES = {
    "floor": ("price", {"minimum": 0}),
    "needed": ("code", "required"),
    "visible": ("code", "nonempty"),
    "mapping": ("city", {"depends_on": "zone"}),
}
HEADER = "price,code,zone,city\n"
CSV = HEADER + "-1,,one,first\n0,\\N,one,second\n3,ref,one,second\n"
ROWS = [
    dict(price=-1, code="", zone="one", city="first"),
    dict(price=0, code=None, zone="one", city="second"),
    dict(price=3, code="ref", zone="one", city="second"),
]


def read(data=CSV, form="csv", fields=FIELDS, rules=RULES, rows=3):
    return snapshot("a"*40, "sample", fields, rules, form, data, rows)


class Record(unittest.TestCase):
    def test_recorded_bounds_are_frozen_before_the_next_revision(self):
        bound = {"minimum": 0}
        rules = {"floor": ("price", bound)}
        old = read(rules=rules)
        bound["minimum"] = 5
        current = read(rules=rules)
        self.assertEqual(old["rules"][0]["check"], {"minimum": 0})
        self.assertEqual(old["rules"][0]["broken"], 1)
        self.assertEqual(current["rules"][0]["broken"], 3)

    def test_count_by_rule_and_keep_the_records_out(self):
        actual = read()
        lines = "\n".join(map(json.dumps, ROWS))
        self.assertEqual(read(lines, "jsonl"), actual)
        self.assertEqual({r["name"]:r["broken"] for r in actual["rules"]},
                         dict(floor=1, needed=1, visible=1, mapping=1))
        self.assertNotIn("second", json.dumps(actual))

    def test_a_missing_determinant_prevents_a_consistency_claim_only(self):
        data = read(CSV.replace(",one,", ",\\N,", 1))
        counts = {r["name"]:r["broken"] for r in data["rules"]}
        self.assertIsNone(counts.pop("mapping"))
        self.assertEqual(counts, dict(floor=1, needed=1, visible=1))

    def test_reject_incomplete_or_ambiguous_values(self):
        for data in [CSV.replace("price", "city"), CSV.replace("-1", "3.5"),
                     CSV.replace("ref,", ""), CSV.replace("0,", "?,"),
                     CSV.replace("one,second", "one,second,extra"), HEADER]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                read(data)
        for data in ['{"price":0,"price":2,"code":"a","zone":"x","city":"y"}',
                     json.dumps(dict(ROWS[0], price=True)), "[]", "null", "{}"]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                read(data, "jsonl", rows=1)

    def test_the_contract_is_part_of_the_observation(self):
        for check in [("city", {"depends_on":"city"}), ("price", "nonempty"),
                      ("other","required"), ("code",{"minimum": 1}),
                      ("price", {"maximum":True}), ("code","present")]:
            with self.subTest(check=check), self.assertRaises(ValueError):
                read(rules={"invalid":check})
        with self.assertRaises(ValueError):
            read(rules={"first":("code","required"),"copy":("code","required")})

    def test_range_ends_are_included_and_optional_nulls_are_excluded(self):
        data = read(CSV.replace("-1", "\\N"), rules={"ceiling": ("price", {"maximum":3})})
        self.assertEqual(data["rules"][0]["broken"],0)
