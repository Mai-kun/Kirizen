"""Audit the recorded Phase 1.1 runs offline, without launching either subject."""

import json
from pathlib import Path
import unittest

import analyze


ROOT = Path(__file__).parent / "evidence"


def rows(stem):
    return [json.loads(line) for line in (ROOT / f"{stem}.jsonl").read_text().splitlines()]


def measured_hash(subject):
    return (ROOT / f"{subject}-pe.txt").read_text().splitlines()[0].split()[-1].lower()


class Evidence(unittest.TestCase):
    def test_analysis_replay(self):
        for path in ROOT.glob("*.jsonl"):
            with self.subTest(run=path.stem):
                saved = path.with_name(path.stem + "-summary.json")
                self.assertEqual(analyze.summarize(rows(path.stem)), json.loads(saved.read_text()))

    def test_launch_pairs(self):
        seen = set()
        for run, count in (("startup", 30), ("paired", 120)):
            data = rows(run)
            self.assertEqual(len(data), 2 * count + 4)
            for r in data:
                self.assertEqual(r["status"], "ok")
                self.assertEqual(r["sha256"], measured_hash("startup"))
                self.assertNotIn(analyze.identity(r), seen)
                seen.add(analyze.identity(r))
                analyze.validate(r)
            warm = [r for r in data if r["stage"] == "warm"]
            self.assertEqual([(r["pair"], r["storage"]) for r in warm],
                             [(i, s) for i in range(count) for s in
                              (("ssd", "hdd") if i % 2 else ("hdd", "ssd"))])

    def test_listener_protocol(self):
        for run, seconds, settle in (("smoke", 2, 0), ("listener", 300, 30)):
            data = rows(run)
            self.assertEqual(data[0]["sha256"], measured_hash("listener"))
            summary = analyze.summarize(data)
            self.assertTrue(summary["exited_cleanly"])
            self.assertTrue(summary["injected_with_other_foreground"])
            checks = {r["test"]: r for r in data if r["kind"] == "check"}
            self.assertEqual(checks["invalid_binding"]["event"], "invalid")
            self.assertEqual(checks["collision"]["event"], "unavailable")
            self.assertEqual(checks["stale_after_rebind"]["event"], "stale")
            self.assertEqual(checks["no_pending_action"]["event"], "idle")
            self.assertEqual(checks["explicit_unregister"]["value"], 0x87)
            self.assertEqual(summary["checks"]["stress_cancel"], 100)
            events = [(r["mode"], r["value"], r["downs"], r["event"])
                      for r in data if r["kind"] == "dispatch"]
            self.assertEqual(events, [("sendinput", 0x86, 4, "accepted")]
                             + [("sendinput", 0x87, 1, "accepted")] * 30
                             + [("posted", 0x87, 1, e) for e in ("accepted", "busy")] * 100)
            for phase, prior in (("idle_before", "registered"), ("idle_after", "post_stress")):
                samples = [r for r in data if r.get("phase") == phase]
                barrier = next(r for r in data if r.get("phase") == prior)
                self.assertGreaterEqual(samples[0]["sample_start"] - barrier["sample_end"],
                                        settle * barrier["freq"])
                self.assertEqual([r["index"] for r in samples], list(range(seconds + 1)))
                self.assertAlmostEqual(summary["resources"][phase]["duration_ms"],
                                       1000 * seconds, delta=100)
                self.assertEqual(summary["resources"][phase]["private_counter_disagreements"], 0)
