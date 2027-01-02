import json
import unittest
from tools.record_calibration import calibration


def record(rows, bins, **settings):
    text = "p,y\n" + "\n".join(rows)
    options = dict(draws=200, seed=7, percentile=95)
    options.update(settings)
    return calibration("a"*40, "items", "rank", "p", "y", "csv", text, len(rows),
                       bins=bins, **options)


class Calibration(unittest.TestCase):
    def test_tied_predictions_do_not_depend_on_the_order_of_labels(self):
        rows = ["0.9,1"]*6 + ["0.9,0"]*4
        data = record(rows, 5)
        self.assertEqual(data, record(rows[::-1], 5))
        self.assertEqual(data["occupied"], 1)
        self.assertEqual(data["error_nano"], 3_000_000_000)
        self.assertAlmostEqual(data["brier"], 0.33)
        self.assertNotIn("0.9", json.dumps(data))

    def test_probability_bins_cancel_only_within_the_same_bin(self):
        rows = ["0.8,1", "0.2,0"]
        self.assertEqual(record(rows, 1)["error_nano"], 0)
        self.assertEqual(record(rows, 2)["error_nano"], 400_000_000)
        self.assertAlmostEqual(record(rows, 2)["brier"], 0.04)

    def test_certain_predictions_and_small_samples(self):
        data = record(["0,0", "1,1"], 2)
        for key in ["brier","limit_nano","error_nano","simulated_total_nano"]:
            self.assertEqual(data[key], 0)
        small = record(["0.5,1"]*29+["0.5,0"]*21, 5)
        self.assertEqual(small["error_nano"], 4_000_000_000)
        self.assertLessEqual(small["error_nano"], small["limit_nano"])

    def test_invalid_exports_stop_recording(self):
        for bad in ["1.000000001,1", "-0.1,0", r"\N,1", r"0,\N", "1,2", "0.2,yes"]:
            with self.assertRaises(ValueError):
                record([bad], 1)
        for options in [dict(bins=0),dict(bins=2),dict(bins=1,draws=0),
                        dict(bins=1,percentile=100),dict(bins=1,seed=-1)]:
            with self.assertRaises(ValueError):
                record(["0.2,0"], **options)
