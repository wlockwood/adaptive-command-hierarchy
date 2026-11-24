"""Resource ownership at the parallel preparation/sequential consumer boundary."""
import io
import threading
import unittest

from ach_data_read_ahead import ReadAhead


class ReadAheadTests(unittest.TestCase):
    def test_ordered_consumption_and_resource_cleanup_across_reused_batches(self):
        resources = []
        second_ready = threading.Event()

        def prepare(row):
            if row == 0:
                self.assertTrue(second_ready.wait(5))
            resource = io.BytesIO(str(row).encode())
            resources.append(resource)
            if row == 1:
                second_ready.set()
            return resource

        ahead = ReadAhead(prepare, workers=2)
        for _ in range(2):
            with ahead:
                for rows in ([0, 1, 2], [3]):
                    with ahead.batch(rows) as prepared:
                        self.assertEqual([(row, resource.read()) for row, resource in prepared],
                                         [(row, str(row).encode()) for row in rows])
                    self.assertTrue(all(resource.closed for resource in resources))

    def test_early_break_waits_for_running_preparation_and_closes_unconsumed_resources(self):
        resources = {}
        running = threading.Event()
        release = threading.Event()

        def prepare(row):
            if row == 1:
                running.set()
                self.assertTrue(release.wait(5))
            resource = io.BytesIO(b'destination bytes')
            resources[row] = resource
            return resource

        with ReadAhead(prepare, workers=2) as ahead:
            with ahead.batch([0, 1, 2]) as prepared:
                for row, resource in prepared:
                    self.assertEqual(row, 0)
                    self.assertFalse(resource.closed)
                    self.assertTrue(running.wait(5))
                    release.set()
                    break
            self.assertIn(1, resources)
            self.assertTrue(all(resource.closed for resource in resources.values()))
            # A canceled batch must not make the shared executor unusable.
            with ahead.batch([3]) as prepared:
                self.assertEqual([row for row, _ in prepared], [3])
            self.assertTrue(resources[3].closed)

    def test_consumer_exception_closes_all_successes_without_masking_error(self):
        resources = []
        ready = threading.Barrier(3)

        def prepare(row):
            resource = io.BytesIO(b'held destination')
            resources.append(resource)
            ready.wait(timeout=5)
            return resource

        with ReadAhead(prepare, workers=3) as ahead:
            with self.assertRaisesRegex(RuntimeError, 'consumer failed'):
                with ahead.batch([0, 1, 2]) as prepared:
                    for _ in prepared:
                        raise RuntimeError('consumer failed')
            self.assertEqual(len(resources), 3)
            self.assertTrue(all(resource.closed for resource in resources))

    def test_prepare_failure_closes_prior_and_running_successes(self):
        resources = []
        ready = threading.Barrier(3)

        def prepare(row):
            resource = io.BytesIO(b'partial or completed destination')
            resources.append(resource)
            ready.wait(timeout=5)
            if row == 1:
                # Preparation owns its partial resource until successful return.
                resource.close()
                raise ValueError('prepare failed')
            return resource

        with ReadAhead(prepare, workers=3) as ahead:
            with self.assertRaisesRegex(ValueError, 'prepare failed'):
                with ahead.batch([0, 1, 2]) as prepared:
                    list(prepared)
            self.assertEqual(len(resources), 3)
            self.assertTrue(all(resource.closed for resource in resources))

    def test_none_resources_and_empty_batches(self):
        with ReadAhead(lambda _: None, workers=1) as ahead:
            with ahead.batch([0, 1]) as prepared:
                self.assertEqual(list(prepared), [(0, None), (1, None)])
            with ahead.batch([]) as prepared:
                self.assertEqual(list(prepared), [])

    def test_close_failure_does_not_abandon_other_resources(self):
        class CloseFailure(io.BytesIO):
            def close(self):
                was_closed = self.closed
                super().close()
                if not was_closed:
                    raise OSError('close failed')

        resources = [CloseFailure(b'first'), io.BytesIO(b'second')]
        with ReadAhead(lambda row: resources[row], workers=2) as ahead:
            with self.assertRaisesRegex(OSError, 'close failed'):
                with ahead.batch([0, 1]) as prepared:
                    self.assertEqual([row for row, _ in prepared], [0, 1])
            self.assertTrue(all(resource.closed for resource in resources))


if __name__ == '__main__':
    unittest.main()
