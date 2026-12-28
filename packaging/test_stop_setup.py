"""Lead-only local checks for the private Setup observer. No installation."""
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


@unittest.skipUnless(os.name == "nt", "Windows Setup probe")
class TestPendingLog(unittest.TestCase):
    def test_log_creation_race(self):
        import stop_setup as probe
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "interrupt.log"
            self.assertFalse(probe.pending(path))
            path.write_bytes(b"Starting")
            self.assertFalse(probe.pending(path))
            with patch.object(Path, "read_bytes", side_effect=PermissionError(13, "sharing")):
                self.assertFalse(probe.pending(path))
            for encoding in ("utf-8", "utf-16-le"):
                path.write_bytes(probe.MARKER.encode(encoding))
                self.assertTrue(probe.pending(path))
