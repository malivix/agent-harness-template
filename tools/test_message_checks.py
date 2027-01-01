"""Only hashes and the direction of a comparison belong in a saved result."""
import hashlib
import json
import unittest
from unittest.mock import patch

if __package__:
    from . import message_checks as checks
else:
    import message_checks as checks

OLD = b'{"type":"record","name":"Item","fields":[]}'
NEW = b'{"type":"record","name":"Item","fields":[{"name":"tag","type":"string"}]}'


class MessageChecks(unittest.TestCase):
    def test_exact_bytes_and_no_excerpt(self):
        with patch.object(checks, "_avro", return_value=False) as read:
            text = checks.avro(OLD, NEW)
        read.assert_called_once_with(OLD, NEW)
        self.assertEqual(json.loads(text), {
            "tool": "avro-1.12.1",
            "writer": hashlib.sha256(OLD).hexdigest(),
            "reader": hashlib.sha256(NEW).hexdigest(),
            "result": "incompatible",
        })
        self.assertTrue(text.endswith("\n"))
        self.assertNotIn("tag", text)

    def test_duplicate_keys_and_remote_references(self):
        for bad in [b'{"n":1,"n":2}', b'{"n":NaN}', b'{"n":1e999}', b'[]', b'']:
            with self.assertRaises(ValueError):
                checks.avro(bad, NEW)
        for key in ["$ref", "$dynamicRef", "$recursiveRef"]:
            schema = json.dumps({"items": {key: "https://example.org/msg"}}).encode()
            with self.assertRaises(ValueError):
                checks.rejected(schema, b'{}', b'{}')

    def test_a_rounded_number_cannot_be_a_counterexample(self):
        with patch.object(checks, "_counterexample", return_value=True):
            with self.assertRaises(ValueError):
                checks.rejected(b'{"enum":[1.00000000000000001]}', b'{"not":{"const":1}}', b'1')

    def test_only_a_counterexample_is_evidence(self):
        with patch.object(checks, "_counterexample", return_value=False):
            with self.assertRaises(ValueError):
                checks.rejected(b'{}', b'{}', b'{"tag":"example"}')
        with patch.object(checks, "_counterexample", return_value=True):
            text = checks.rejected(b'{}', b'{"type":"integer"}', b'{"tag":"example"}')
        self.assertNotIn("example", text)
        self.assertEqual(json.loads(text)["result"], "incompatible")

    def test_rejects_an_unsupported_reference_version(self):
        with patch.object(checks, "version", return_value="0"):
            with self.assertRaises(ValueError):
                checks.avro(OLD, NEW)
            with self.assertRaises(ValueError):
                checks.rejected(b'{}', b'{}', b'{}')


if __name__ == "__main__":
    unittest.main()
