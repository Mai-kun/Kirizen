"""Reject local profile and registry paths in uncompressed release images."""
import re
import stat
import sys
from pathlib import Path


LOCAL = re.compile(
    rb"(?i)(?:[a-z]:[\\/]+(?:users|documents and settings|projects)[\\/]+"
    rb"|/(?:home|Users)/[^/\\\x00\r\n]+/|/mnt/[a-z]/projects/"
    rb"|[\\/]\.cargo[\\/]registry[\\/]src[\\/])"
)


def check(path):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or (
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    ):
        raise ValueError("Expected a regular release image")
    data = path.read_bytes()
    # Include UTF-16 paths without printing the matched string into a build log.
    if LOCAL.search(data) or LOCAL.search(data.replace(b"\0", b"")):
        raise ValueError(f"{path.name} contains a local build path. Rebuild with path remapping.")


if __name__ == "__main__":
    if not sys.argv[1:]:
        raise SystemExit("Supply the uncompressed executable paths")
    for arg in sys.argv[1:]:
        check(Path(arg))
