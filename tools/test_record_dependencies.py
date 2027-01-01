"""Exercise controlled failures without network, clocks or notifications."""
import unittest
from record_dependencies import attempt, disable, record


def normal(stub):
    try:
        return stub()
    except (TimeoutError, ConnectionRefusedError):
        return "fallback"


def expected(value):
    return value == "fallback"


class Dependencies(unittest.TestCase):
    def test_injected_calls_and_reached_assertions_are_distinct(self):
        for fault in ("timeout", "refused"):
            result = attempt("shop", "stock", fault, normal, expected)
            self.assertEqual((result["hits"], result["assertion"]), (1, "passed"))
        missed = attempt("shop", "stock", "refused", lambda stub: "fallback", expected)
        self.assertEqual(missed["hits"], 0)
        unchecked = attempt("shop", "stock", "timeout", normal, None)
        self.assertEqual(unchecked["assertion"], "missing")
        failed = attempt("shop", "stock", "timeout", normal, lambda value: False)
        self.assertEqual(failed["assertion"], "failed")

    def test_bad_reply_and_server_status_are_actual_fixture_outcomes(self):
        for fault, value in (("body", b"{"), ("server", 503)):
            result = attempt("shop", "stock", fault, normal, lambda seen: seen == value)
            self.assertEqual(result["assertion"], "passed")

    def test_control_and_blocked_call_are_both_exercised(self):
        result = disable("entry", "shop", "stock", normal, lambda v: v == "ok")
        self.assertTrue(result["healthy"])
        self.assertFalse(result["valid"])
        self.assertEqual(result["hits"], 1)
        ignored = disable("entry", "shop", "stock", lambda stub: "ok", bool)
        self.assertFalse(ignored["healthy"])

    def test_recorded_samples_are_frozen(self):
        points = [[0, 0], [1, 1]]
        run = attempt("shop", "stock", "timeout", normal, expected,
                      observe=lambda: dict(points=points, metric="errors", valid=True,
                                           elapsed_ms=2, alerts=[], complete=True))
        points.clear()
        report = record("head", 1, [run], [])
        self.assertEqual(report["count"], 1)
        self.assertEqual(report["attempts"][0]["monitor"]["points"], [[0, 0], [1, 1]])
        self.assertFalse(report["attempts"][0]["monitor"]["retried"])

    def test_invalid_fault_and_non_boolean_assertion_are_rejected(self):
        with self.assertRaises(ValueError):
            attempt("shop", "stock", "unknown", normal, expected)
        with self.assertRaises(ValueError):
            attempt("shop", "stock", "timeout", normal, lambda value: None)

    def test_a_bad_callback_invocation_cannot_count_as_an_injection(self):
        def wrong(stub):
            try:
                stub("unexpected")
            except TypeError:
                return "fallback"

        with self.assertRaises(ValueError):
            attempt("shop", "stock", "timeout", wrong, expected)

    def test_checking_the_result_cannot_trigger_the_injection(self):
        with self.assertRaises(ValueError):
            attempt("shop", "stock", "server", lambda stub: stub, lambda fn: fn() == 503)

    def test_observing_the_result_cannot_create_a_retry(self):
        saved = []

        def exercise(stub):
            saved.append(stub)
            return stub()

        def observe():
            saved[0]()
            return {}

        with self.assertRaises(ValueError):
            attempt("shop", "stock", "server", exercise, lambda value: value == 503,
                    observe=observe)
