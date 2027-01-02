import json
import unittest
from tools.record_groups import privacy, slices


def export(rows):
    return "area,year,kind\n"+"\n".join(rows), len(rows)


def summary(rows, keys=("area","year"), category="kind", limit="0.5"):
    return privacy("a"*40, "items", keys, category, "csv", *export(rows),
                   minimum_k=2, minimum_l=2, maximum_t=limit)


def quality(text, count, minimum=5):
    return slices("a"*40, "items", "recall", "region", "hit", ["east","west"],
                  minimum, "csv", "region,hit\n"+text, count)


class Groups(unittest.TestCase):
    def test_keep_only_aggregates(self):
        rows = ["secretA,one,rare", "secretA,two,other", "secretA,two,other",
                "secretA,two,other"]
        result = summary(rows)
        self.assertEqual((result["k"],result["l"],result["t"]),(1,1,[3,4]))
        reordered = ["year,area,kind"]
        for line in rows[::-1]:
            area, year, kind = line.split(",")
            reordered.append(f"{year},{area},{kind}")
        self.assertEqual(result, privacy("a"*40, "items", ("year","area"), "kind",
                                         "csv", "\n".join(reordered), len(rows),
                                         minimum_k=2, minimum_l=2, maximum_t="0.5"))
        for value in ["secretA","one","rare","other"]:
            self.assertNotIn(value,json.dumps(result))

    def test_two_fields_and_repeated_values(self):
        rows = ["a,x,p","a,x,q","b,x,q","b,x,r"]
        result = summary(rows)
        self.assertEqual((result["k"],result["l"],result["t"]),(2,2,[1,4]))
        self.assertEqual(summary(rows*2)["k"],4)
        self.assertEqual(summary(["a,x,p","b,x,p"])["t"],[0,1])

    def test_refuse_unknown_fields_or_missing_values(self):
        for row in [r"a,\N,p",r"a,x,\N","a,x", "a,,p"]:
            with self.assertRaises(ValueError):
                summary([row])
        for keys in [(),("area","area"),("kind","area")]:
            with self.assertRaises(ValueError):
                summary(["a,x,p"], keys)
        with self.assertRaises(ValueError):
            summary(["a,x,p"],limit="1.1")

    def test_never_export_a_suppressed_count_or_total(self):
        r = quality("east,1\n"*5+"west,0\n"*4,9)
        self.assertEqual(r["groups"],[dict(name="east",counts=[5,5]),dict(name="west",counts=None)])
        self.assertEqual(r,quality("east,1\n"*5,5))
        self.assertNotIn("rows",r)

    def test_unexpected_labels_and_non_binary_outcomes_stop_the_scan(self):
        for row in ["east,2","north,1",r"east,\N"]:
            with self.assertRaises(ValueError):
                quality(row,1)
        with self.assertRaises(ValueError):
            quality("east,1",1,0)
