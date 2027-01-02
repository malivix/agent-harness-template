"""A trusted local callback supplies the actual responses on a fresh instance."""
import unittest
from concurrent.futures import ThreadPoolExecutor
from threading import Barrier

from record_register import record


class Register(unittest.TestCase):
    def test_completed_calls_are_ordered_by_the_recorder(self):
        def run(client):
            client.write("one", 4)
            self.assertEqual(client.read("one"), 4)
            self.assertEqual(client.read("two"), 0)

        state = {}
        snapshot = record("a", lambda k: state.get(k, 0), state.__setitem__, run)
        self.assertEqual(snapshot["events"], [
            [1, 2, "one", "write", 4], [3, 4, "one", "read", 4],
            [5, 6, "two", "read", 0]])

    def test_callbacks_can_overlap(self):
        barrier = Barrier(2)

        def run(client):
            with ThreadPoolExecutor(2) as pool:
                future = pool.submit(client.write, "one", 5)
                client.read("one")
                future.result()

        def write(key, value):
            barrier.wait()

        def read(key):
            barrier.wait()
            return 0

        snapshot = record("b", read, write, run)
        self.assertEqual([x[0] for x in snapshot["events"]], [1, 2])
        self.assertEqual(sorted(x[1] for x in snapshot["events"]), [3, 4])

    def test_a_swallowed_error_invalidates_the_recording(self):
        def run(client):
            with self.assertRaises(KeyError):
                client.read("one")

        with self.assertRaises(ValueError):
            record("c", {}.__getitem__, {}.__setitem__, run)

    def test_an_empty_workload_is_unknown(self):
        with self.assertRaises(ValueError):
            record("d", {}.__getitem__, {}.__setitem__, lambda client: None)
