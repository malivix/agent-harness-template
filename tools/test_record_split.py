import json
import unittest
from tools.record_split import split

FIELDS = {"sku": "text", "stock": "integer"}


def sample(train, test):
    return split("a"*40, "items", FIELDS, "csv", (train, train.count("\n")),
                 (test, test.count("\n")))


class Split(unittest.TestCase):
    def test_compare_distinct_complete_rows_by_name(self):
        r = sample("sku,stock\nvalueA,1\nvalueA,1\nvalueB,2",
                   "stock,sku\n1,valueA\n1,valueA\n3,valueB")
        self.assertEqual((r["training"], r["testing"], r["shared"]), (3,3,1))
        self.assertNotIn("valueA", json.dumps(r))

    def test_within_one_side_only_is_not_overlap(self):
        r = sample("sku,stock\nx,1\nx,1", "sku,stock\nx,2")
        self.assertEqual(r["shared"], 0)

    def test_missing_or_incompatible_partitions(self):
        for text in ["sku,stock", "sku,missing\nx,2", "sku,sku\nx,2",
                     "sku,stock\nx,b", "sku,stock\nx,\\N"]:
            with self.assertRaises(ValueError):
                sample("sku,stock\nx,1", text)
