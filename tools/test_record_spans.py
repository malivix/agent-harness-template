"""Only local fixture operations."""
import unittest
from unittest.mock import patch

from record_spans import record, source_links


class Spans(unittest.TestCase):
    def test_explicit_code_edges_are_distinct_and_ambiguous_names_stay_open(self):
        code = 'trace.client("front","stock",root)'
        self.assertEqual(source_links([code, code]), [("front", "stock")])
        self.assertIsNone(source_links(['trace.client("front",who,root)']))
        self.assertIsNone(source_links(['trace.client(**args)']))

    def test_aliased_calls_are_not_a_clean_inventory(self):
        for source in ['send = trace.client\nsend("front","tax",root)',
                       'other = trace\nother.client("front","tax",root)',
                       'getattr(trace, "client")("front","tax",root)']:
            self.assertIsNone(source_links([source]), source)

    def test_only_context_propagation_connects_a_consumer(self):
        def fixture(trace):
            with trace.entry("front") as root:
                with trace.client("front", "stock", root) as sent:
                    pass
            with trace.consumer("front", "stock", sent):
                pass
            with trace.consumer("front", "stock", None):
                pass
        with patch("record_spans.monotonic_ns", side_effect=[1000*i for i in range(20)]):
            both = record("purchase", 5, 1, {"now":fixture,"old":fixture},
                          {"now":[],"old":[]}, head="now")
        now=both["head"]
        self.assertEqual(now["count"], 4)
        calls=sorted(now["spans"],key=lambda x:x[1])
        self.assertEqual([x[3] for x in calls],[None,1,2,None])
        self.assertEqual(calls[0][0],calls[2][0])
        self.assertNotEqual(calls[0][0],calls[3][0])

    def test_a_partial_export_is_not_an_empty_inventory(self):
        def fixture(trace):
            try:
                with trace.entry("front"):
                    raise RuntimeError("interrupted")
            except RuntimeError:
                pass
        with self.assertRaises(ValueError):
            record("purchase",5,1,{"now":fixture,"old":fixture},{"now":[],"old":[]},head="now")


if __name__ == "__main__":
    unittest.main()
