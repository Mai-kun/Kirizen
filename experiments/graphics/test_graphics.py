"""Short pure-fixture tests. No desktop reads, window creation or key injection."""
import unittest
import numpy as np
from run import difference, schedule
from fixture import reference, expected_overlay
from summarize import summarize


class Checks(unittest.TestCase):
    def test_exact_rgb_and_padding_policy(self):
        image = reference(1920, 1080, 27)
        test = image.copy()
        test[:, :, 3] = 0
        self.assertEqual(difference(test, image), 0)
        test[-1, -1, 0] ^= 1
        self.assertEqual(difference(test, image), 1)
        self.assertEqual(difference(reference(1920, 1080, 26), image), 1920*1080)
        self.assertGreater(difference(image[::-1], image), 0)
        self.assertGreater(difference(image[:, :, [2, 1, 0, 3]].copy(), image), 0)

    def test_negative_seam_and_label(self):
        source = reference(3840, 1080, 187)
        frame = expected_overlay(3840, 1080, 187, (1918, 201, 1922, 350))
        np.testing.assert_array_equal(frame[202, 1919:1921], source[202, 1919:1921])
        self.assertEqual(frame[202, 1921].tolist(), [255]*4)
        self.assertEqual(frame[202, 1922, :3].tolist(), (source[202, 1922, :3] >> 1).tolist())
        self.assertEqual(frame[13, 14].tolist(), [255]*4)
        self.assertEqual(frame[8, 8, :3].tolist(), [0]*3)
        with self.assertRaises(ValueError):
            expected_overlay(320, 100, 1, (-1, 0, 90, 90))

    def test_counterbalanced_orders(self):
        for suite, n in (("capture", 3), ("overlay", 2)):
            rows = list(schedule(suite, 30))
            self.assertEqual(len(rows), n*30)
            for i in range(n):
                self.assertEqual(len({r[0] for r in rows[i::n]}), n)

    def test_timeouts_retained(self):
        base = dict(backend="gdi", screen="primary", case="static")
        s = summarize([dict(base, status=k) for k in ("timeout", "error")])
        self.assertEqual(s["total"], dict(attempted=2, failed=1, timeouts=1, successful=0))
