import ctypes
import os
import unittest
from types import SimpleNamespace

import analyze
import observer


class Observation(unittest.TestCase):
    def test_creation_clock_bridge(self):
        row = dict(request=100, freq=1000, created=120000,
                   anchor_before=[89, 0, 91], anchor_after=[109, 200000, 111])
        self.assertEqual(list(analyze.creation_offsets(row)), [2, 2])
        with self.assertRaises(ValueError):
            list(analyze.creation_offsets(row | {"anchor_after": [111, 200000, 109]}))

    def test_self_sample(self):
        # Windows pseudo handle for the current process. No instrumented child.
        me = SimpleNamespace(pid=os.getpid(), _handle=-1, poll=lambda: None)
        self.assertEqual(ctypes.sizeof(observer.Memory), 96)
        self.assertEqual(observer.Memory.private_ws.offset, 80)
        before = observer.qpc()
        row = observer.snapshot(me)
        self.assertLessEqual(before, row["sample_start"])
        self.assertLessEqual(row["sample_end"], observer.qpc())
        self.assertEqual(row["created"], observer.creation(me))
        self.assertGreater(row["threads"], 0)
        self.assertGreater(row["private_ws"], 0)
        self.assertLessEqual(row["private_ws"], row["ws"])
        self.assertGreater(row["cycles"], 0)
        self.assertGreater(row["system_commit"], row["private_commit"])
        self.assertGreater(row["system_available"], 0)
        self.assertGreater(len(observer.modules(me)), 0)
        with self.assertRaises(ValueError):
            observer.thread_stats(me.pid, row["created"] + 1)
        me.pid += 1
        with self.assertRaises(ValueError):
            observer.creation(me)

    def test_nearest_rank_and_failed_attempts(self):
        self.assertEqual(analyze.stats(reversed(range(1, 101))),
                         dict(n=100, min=1, max=100, p50=50, p95=95, p99=99))
        self.assertEqual(analyze.stats([]), {"n": 0})
        self.assertEqual(analyze.stats([1, 2])["p99"], 2)
        self.assertEqual(analyze.counts([{"status": s} for s in ["ok", "timeout", "error"]]),
                         dict(attempted=3, successful=1, failed=1, timeouts=1))

    def test_system_busy_includes_kernel_idle(self):
        zero = dict(system_idle=0, system_user=0, system_kernel=0)
        self.assertEqual(analyze.load_percent(zero, dict(system_idle=60, system_kernel=80,
                                                         system_user=20)), 40)
        self.assertIsNone(analyze.load_percent(zero, zero))
        end = dict(system_idle_end=50, system_kernel_end=60, system_user_end=40)
        self.assertEqual(analyze.batch_busy([zero, end]), 50)

    def test_intervals_and_identity(self):
        row = dict(kind="startup", status="ok", freq=10_000_000, request=1, launch_start=2,
                   launch_end=6, main=3, ready=4, read_start=7, received=8, exit=9, pid=7,
                   child_pid=7, created=42, exit_filetime=42, exit_code=0, stage="warm")
        # Coarse FILETIME stamps may coincide and the child may outrun the API.
        analyze.validate(row)
        self.assertEqual(analyze.elapsed(row, "request", "ready"), 0.0003)
        self.assertEqual(analyze.elapsed(row, "launch_end", "main"), -0.0003)
        for bad in [{"created": 43}, {"pid": 6}, {"main": 0}, {"received": 11},
                    {"exit_code": 1}, {"freq": 0}]:
            with self.assertRaises(ValueError):
                analyze.validate(row | bad)

    def test_dispatch_and_idle(self):
        row = dict(kind="dispatch", status="ok", freq=1000, pid=7, created=5,
                   trigger=3, received=5, processed=6, observed=7)
        analyze.validate(row)
        with self.assertRaises(ValueError):
            analyze.validate(row | {"received": 7})
        sample = dict(kind="sample", status="ok", freq=1000, pid=7, created=5,
                      sample_start=1, sample_end=2, private_ws=1048576, ws=2000000,
                      peak_ws=3000000, native_private_ws=1048576, user_100ns=10,
                      kernel_100ns=1, system_idle=8, system_kernel=9, system_user=1,
                      private_commit=2000000, peak_commit=2000000, threads=1,
                      handles=2, reads=1, read_bytes=4, faults=5, cycles=9,
                      context_switches=5, phase="idle_before")
        later = sample | dict(sample_start=1001, sample_end=1002, private_ws=1048577,
                              user_100ns=10010)
        result = analyze.summarize([sample, later])["resources"]["idle_before"]
        self.assertEqual(result["cpu_ms"], 1)
        self.assertEqual(result["one_cpu_pct"], 0.1)
        self.assertEqual(result["above_1_MiB"], 1)
        self.assertEqual(result["private_counter_disagreements"], 1)
        with self.assertRaises(ValueError):
            analyze.summarize([sample, later | {"created": 6}])


if __name__ == "__main__":
    unittest.main()
