"""Assemble the release notices from the pinned Rust distribution and project inventory."""
from pathlib import Path
import hashlib
import os
import re
import html

ROOT = Path(__file__).resolve().parents[1]
DIGEST = '626556344c12679d7cab2c1aa2ce80de01937b62c2c88c62f0650a469be18799'


def assemble():
    path = Path(os.environ.get('KIRIZEN_RUST_COPYRIGHT', ROOT / 'target/COPYRIGHT-library.html'))
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != DIGEST:
        raise ValueError('Expected the approved rustc 1.100.1 COPYRIGHT-library.html')
    # Preserve license text and contributor attribution including encoded characters.
    text = html.unescape(re.sub(r'<[^>]+>', '', data.decode('utf8')))
    lines = [line.rstrip() for line in text.splitlines()]
    return ((ROOT / 'THIRD_PARTY_NOTICES.txt').read_bytes() +
            b'\n\nRust standard library 1.100.1\n' +
            ('\n'.join(line for line in lines if line) + '\n').encode('utf8'))


if __name__ == '__main__':
    import sys
    sys.stdout.buffer.write(assemble())
