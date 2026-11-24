"""Bounded read-only preparation with sequential, ordered consumption.

The caller supplies a bounded batch of rows. ``prepare(row)`` runs in a worker
and returns either None or an owned resource with an idempotent ``close()``.
It must close any partial resource itself if it raises. Workers must not mutate
source data; validation and deletion belong to the sequential consumer.

Resources remain valid inside ``batch`` and are all closed before it exits,
including unconsumed running successes after a consumer stops or fails.
"""
from concurrent.futures import CancelledError, ThreadPoolExecutor
from contextlib import contextmanager


class ReadAhead:
    def __init__(self, prepare, workers=16):
        self.prepare = prepare
        self.workers = workers
        self._executor = None

    def __enter__(self):
        if self._executor is not None:
            raise RuntimeError('ReadAhead context is already open')
        self._executor = ThreadPoolExecutor(max_workers=self.workers,
                                            thread_name_prefix='ach-read-ahead')
        return self

    def __exit__(self, exc_type, exc, traceback):
        executor, self._executor = self._executor, None
        if executor is not None:
            executor.shutdown(wait=True, cancel_futures=True)

    @contextmanager
    def batch(self, rows):
        """Yield ordered (row, resource) pairs; own resources until batch exit.

        Cancel queued preparation on every exit and wait for running work before
        closing every success. A consumer exception takes precedence over a
        background preparation or close failure; otherwise the first background
        failure is propagated after all cleanup has been attempted.
        """
        if self._executor is None:
            raise RuntimeError('ReadAhead.batch requires an open ReadAhead context')
        futures = []
        consumer_failed = False
        try:
            for row in rows:
                futures.append((row, self._executor.submit(self.prepare, row)))
            yield ((row, future.result()) for row, future in futures)
        except BaseException:
            consumer_failed = True
            raise
        finally:
            # Cancel first so waiting for one worker does not launch queued work.
            for _, future in futures:
                future.cancel()
            cleanup_error = None
            for _, future in futures:
                try:
                    resource = future.result()
                except CancelledError:
                    continue
                except BaseException as error:
                    if cleanup_error is None:
                        cleanup_error = error
                    continue
                try:
                    if resource is not None:
                        resource.close()
                except BaseException as error:
                    if cleanup_error is None:
                        cleanup_error = error
            if cleanup_error is not None and not consumer_failed:
                raise cleanup_error
