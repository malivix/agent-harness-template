import json
import unittest
from tools.record_samples import _index, samples


def record(a, b, edges=None, **options):
    def export(values):
        return "size\n"+"\n".join(values), len(values)
    bins = {} if edges is None else {"size": edges}
    return samples("a"*40, "items", "winter", {"size":"kg"}, "csv", export(a), export(b),
                   bins=bins, **options)


class Samples(unittest.TestCase):
    def test_symmetric_scores(self):
        a, b = [40, 30], [29, 41]
        self.assertEqual(_index(a, b), _index(b, a))

    def test_exact_distances_and_order(self):
        a,b = ["0","0","1"], ["1","0"]
        r = record(a,b)
        f = r["features"][0]
        self.assertAlmostEqual(f["ks"], 1/6)
        self.assertAlmostEqual(f["w1"], 1/6)
        self.assertEqual(r, record(a[::-1],b[::-1]))
        self.assertIsNone(f["bins"])
        f = record(["0"], ["0.000000001"])["features"][0]
        self.assertEqual((f["ks"], f["w1"]), (1, 1e-9))

    def test_constant_ties_and_reproducibility(self):
        controls = dict(seed=5, draws=200, percentile=90)
        values = ["-1", "0", "0", "1"]
        r = record(values, values, ["0","1"], **controls)
        bins = r["features"][0]["bins"]
        self.assertEqual(bins["reference"], [1,2,1])
        self.assertEqual(sum(bins["boundary"]), 4)
        self.assertEqual(r, record(values[::-1],values,["0","1"], **controls))
        self.assertNotEqual(bins["scheme"], record(values,values,["0","0.1"], **controls)
                            ["features"][0]["bins"]["scheme"])
        self.assertEqual(record(["0"],["0"],["0"],**controls)
                         ["features"][0]["bins"]["boundary"], [0,1])

    def test_empty_invalid_or_incomplete_is_not_a_zero_distance(self):
        for bad in [[], ["NaN"], [r"\N"], ["1e12"]]:
            with self.assertRaises(ValueError):
                record(bad,["0"])
        for edges in [[],["0","-1"],["1","1.0"]]:
            with self.assertRaises(ValueError):
                record(["1"],["0"],edges,seed=5,draws=20,percentile=90)
        with self.assertRaises(ValueError):
            record(["1"],["0"],["0"])
        with self.assertRaises(ValueError):
            record(["1"],["0"],["0"],seed=1,draws=0,percentile=95)

    def test_multiple_features_do_not_export_observations(self):
        def export(x):
            return json.dumps({"size":x,"cost":"0"}),1
        r = samples("a"*40,"items","summer",{"size":"kg","cost":"cents"},
                    "jsonl",export("99887.123"),export("99888.123"),
                    bins={"size":["99887.5"]},seed=3,draws=100,percentile=90)
        self.assertEqual([x["w1"] for x in r["features"]],[1,0])
        self.assertNotIn("99887",json.dumps(r))
        self.assertIsNone(r["features"][1]["bins"])
