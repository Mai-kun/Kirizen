"""Offline checks for trial classification and quantile denominators."""
import unittest
from analyze_region import report
from audit import capture, distribution, handle_snapshot
from qualification.analyze import describe, paired


class Replay(unittest.TestCase):
    def test_listener_sample_bound_to_creation(self):
        record = dict(pid=1, created=2, start=10, end=20, before=1, after=1, types={"Key": 1})
        handle_snapshot(record, (1, 2))
        with self.assertRaises(ValueError):
            handle_snapshot(record, (1, 3))
        with self.assertRaises(ValueError):
            handle_snapshot(record | {"after": 2}, (1, 2))

    def test_near_match_preserves_failed_trial(self):
        failed = dict(request=100, freq=1000, near_response=120, status="timeout")
        result = describe([failed], internal_only=False)
        self.assertEqual(result["timeouts"], 1)
        self.assertEqual(result["near_response"]["p50"], 20)
        self.assertNotIn("response", result)

    def test_mismatched_fixtures_are_not_pairs(self):
        row = dict(request=1, index=2, points=[1, 2, 3, 4])
        with self.assertRaises(ValueError):
            paired({0: {"A": row, "B": row | {"index": 3}}}, "A", "B", ("response",))

    def test_scarce_tail(self):
        self.assertEqual(distribution(range(30))['p99'],29)

    def test_cancellation_rejects_output(self):
        data = dict.fromkeys(('main discovery discovered capture_start dib_start dib blit_start '
                              'blit_end flush transfer_start frozen dim_start dim_end window_start '
                              'window_end show submit returned focused closed cleanup cancel').split(),1)
        data.update(pid=1,event="result",bounds=[-1920,0,3840,1080],bad=0,presents=1,paints=0)
        capture(data)
        for key in ("bytes","crop","crop_bad"):
            with self.assertRaises(ValueError):
                capture(data | {key:0})

    def test_count_failures_and_slow_events(self):
        base=dict(system_kernel=1000,system_user=2000,system_idle=100)
        t=dict(kind="trial",case="reference",mode="S",variant="direct",status="ok",
               request=0,vis_start=9,visible=10,down_start=11,move_start=12,
               response=50,dismissed=51,freq=1000,after=base)
        out=report([dict(kind="host",before=base),t,t|dict(status="timeout"),t|dict(status="error"),
                    t|dict(response=480,dismissed=481)])
        group=out["groups"]["S/direct/reference"]
        self.assertEqual(group['attempted'],4)
        self.assertEqual(group['successful'],2)
        self.assertEqual(group['request_response_le_50'],1)
        self.assertEqual(group['request_response']['max'],480)
        self.assertEqual(group['timeouts'],1)


if __name__=="__main__":
    unittest.main()
