import json
import unittest
from tools.record_data_rows import skew


def record(a, b, tolerance="0.1"):
    return skew("a"*40, "items", "id", {"weight": ("kg", "v1", tolerance)}, "csv",
                ("id,weight\n" + a, len(a.splitlines())),
                ("id,weight\n" + b, len(b.splitlines())))


class Skew(unittest.TestCase):
    def test_exact_join_and_nulls(self):
        data = record("private,0.3\nb,0.300000001\nc,\\N\nd,\\N\ne,1\n",
                      "c,\\N\nd,0\nprivate,0.2\nb,0.2\n")
        self.assertEqual((data["paired"], data["served"], data["recomputed"]), (4, 5, 4))
        self.assertEqual(data["features"][0]["different"], 2)
        self.assertEqual(data["features"][0]["tolerance_nano"], 100000000)
        self.assertNotIn("private", json.dumps(data))
        self.assertEqual(record("", "a,1\n")["paired"], 0)

    def test_check_values_and_keys(self):
        for bad in ["a,1\na,2", "\\N,1", ",1", "a,NaN", "a,4e-7", "a,0.0000000001",
                    "a,4611686018.427387904"]:
            with self.assertRaises(ValueError):
                record(bad, "")
        edge = "4611686018.427387903"
        data = record("a," + edge, "a,-" + edge, edge)
        self.assertEqual(data["features"][0]["different"], 1)
        for bad in ["-0.1", "0.0000000001", 0.1, None]:
            with self.assertRaises(ValueError):
                record("", "", bad)

    def test_features_have_distinct_tolerances(self):
        features = {"a": ("mm", "v1", "0"), "b": ("mm", "v1", "0.0000001")}
        old = ('{"id":"x","a":"0","b":"0"}', 1)
        new = ('{"b":"0.0000001","id":"x","a":"0.0000001"}', 1)
        data = skew("a"*40, "items", "id", features, "jsonl", old, new)
        self.assertEqual([x["different"] for x in data["features"]], [1, 0])
        with self.assertRaises(ValueError):
            skew("a"*40, "items", "id", features, "jsonl", old, (new[0], 2))
