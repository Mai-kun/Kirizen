"""Use synthetic bytes. Never print the path that triggered a rejection."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from binary_privacy import check


class ImagePrivacy(unittest.TestCase):
    def test_build_paths(self):
        private = "synthetic-account"
        with TemporaryDirectory() as work:
            path = Path(work) / "fixture.bin"
            for value in [
                "\\".join(["C:", "Users", private, "source.rs"]),
                "/".join(["", "home", private, "cargo", "lib.rs"]),
                "/".join(["", "mnt", "q", "Projects", private, "lib.rs"]),
                "/".join(["", private, ".cargo", "registry", "src", "lib.rs"]),
            ]:
                for encoding in ("utf-8", "utf-16le", "utf-16be"):
                    with self.subTest(encoding=encoding):
                        path.write_bytes(b"MZ\x00" + value.encode(encoding))
                        with self.assertRaises(ValueError) as caught:
                            check(path)
                        self.assertNotIn(private, str(caught.exception))
            path.write_bytes(b"\x7fELF\x00/build/cargo/registry/src/package/lib.rs")
            check(path)


if __name__ == "__main__":
    unittest.main()
