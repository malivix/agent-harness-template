"""An import cannot make old events fresh."""
import unittest
from tools.record_data_rows import freshness

FIELDS = {"region":"text", "updated":"text"}
WINDOWS = {"east": (3600, False), "west": (3600, True)}
CLOCK = "2027-01-03T12:00:00Z"


def record(data, count=2, windows=WINDOWS, clock=CLOCK):
    return freshness("a"*40, "items", FIELDS, "region", "updated", windows, clock,
                     "csv", "region,updated\n"+data, count)


class Freshness(unittest.TestCase):
    def test_normalize_before_selecting_the_latest_event(self):
        snap = record("east,2027-01-03T18:00:00+09:00\neast,2027-01-03T10:45:00-01:00\n")
        east, west = snap["entries"]
        self.assertEqual(snap["clock_s"] - east["latest_s"], 900)
        self.assertEqual(east["valid"], 2)
        self.assertEqual(west["rows"], 0)
        self.assertIsNone(west["latest_s"])
        self.assertTrue(west["closed"])

    def test_incomplete_times_stay_visible(self):
        for bad in ["2027-02-29T00:00:00Z", "2027-01-03T11:00:00", r"\N", "2027-01-03T11:00:00+00:60"]:
            with self.subTest(bad=bad):
                east = record(f"east,{bad}\neast,{CLOCK}\n")["entries"][0]
                self.assertEqual(east["rows"],2)
                self.assertEqual(east["valid"],1)

    def test_reject_undeclared_groups_and_missing_clocks(self):
        for args in [dict(clock=None), dict(clock="2027-01-01"), dict(windows={}),
                     dict(windows={"east":(10, "yes")}),dict(windows={"west":(60,False)})]:
            with self.subTest(args=args), self.assertRaises(ValueError):
                record(f"east,{CLOCK}\n",1,**args)
