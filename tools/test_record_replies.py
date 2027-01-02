"""Only trusted in-memory fixtures are called."""
import json
import unittest

from record_replies import Reply, Request, record


class Replies(unittest.TestCase):
    def setUp(self):
        self.route = "/items/{id}"
        self.operation = {"parameters": [
            {"name": "id", "in": "path", "required": True, "example": 3},
            {"name": "q", "in": "query", "example": "one two"}]}
        self.options = dict(revision="1" * 40, spec="api/openapi.json",
                            seed=2, prefix="/api", ready=True)

    def capture(self, callback, requests=()):
        doc = {"openapi": "3.0.3", "paths": {self.route: {"get": self.operation}}}
        return record(callback, document=json.dumps(doc), examples={"first": ("GET", self.route)},
                      tests=requests, **self.options)

    def test_examples_are_distinct_from_test_calls(self):
        called = []

        def fixture(method, path, body):
            called.append((method, path, body))
            return Reply(200, {"X-Page": "1"}, {"id": 3})

        result = self.capture(fixture, [Request("second", "GET", "/api/items/8")])
        self.assertEqual(called[0], ("GET", "/api/items/3?q=one+two", None))
        self.assertEqual(result["count"], 2)
        self.assertEqual([x["generated"] for x in result["requests"]], [True, False])
        self.assertEqual(result["requests"][0]["headers"], [["X-Page", "1"]])

    def test_empty_and_json_null_differ(self):
        self.assertEqual(self.capture(lambda *_: Reply(204, {}))["requests"][0]["body"], [])
        self.assertEqual(self.capture(lambda *_: Reply(200, {}, None))["requests"][0]["body"], [None])

    def test_stopped_fixture_is_never_called(self):
        self.options["ready"] = False
        with self.assertRaises(ValueError):
            self.capture(lambda *_: self.fail())

    def test_missing_example_and_duplicate_case_never_call_the_fixture(self):
        with self.assertRaises(ValueError):
            self.capture(lambda *_: self.fail(), [Request("first", "GET", "/api/items/3")])
        del self.operation["parameters"][0]["example"]
        with self.assertRaises(ValueError):
            self.capture(lambda *_: self.fail())

    def test_transport_failure_cannot_be_a_reply(self):
        def stopped(*_):
            raise ConnectionError

        with self.assertRaises(ConnectionError):
            self.capture(stopped)

    def test_literal_body_example(self):
        self.operation["requestBody"] = {"required": True, "content": {
            "application/json": {"example": {"n": 7}}}}
        calls = []
        self.capture(lambda *args: calls.append(args) or Reply(204, {}))
        self.assertEqual(calls[0][-1], {"n": 7})
