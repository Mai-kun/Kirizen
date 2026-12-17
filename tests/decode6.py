"""Independent ImageMagick decode of known synthetic release-test output."""
import json
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1]).resolve(strict=True)


def decode(name, size, mode):
    path = root / name
    dims = subprocess.check_output(['magick','identify','-format','%wx%h',str(path)])
    assert dims.decode() == size
    return subprocess.check_output(['magick',str(path),'-depth','8', mode + ':-'])


for name in ['black1.png','black2.png']:
    pixels = decode(name, '5x3', 'rgb')
    assert pixels == b''.join(bytes([0 if x and y else 255])*3 for y in range(3) for x in range(5))
    data = (root/name).read_bytes()
    chunks, i = [], 8
    while i < len(data):
        chunks.append(data[i+4:i+8].decode())
        i += int.from_bytes(data[i:i+4],'big') + 12
    assert i == len(data) and set(chunks)=={'IHDR','IDAT','IEND'}
    assert data == (root/'black1.png').read_bytes()
    print(json.dumps(dict(name=name,chunks=chunks,exact=True,identical=True)))

expected = bytearray()
alpha = bytearray()
for y in range(1080):
    for x in range(1920):
        rgb = bytes([255*x//1919,255*y//1079,255*(x+y)//2998])
        expected.extend(rgb)
        alpha.extend(rgb if x%4 else bytes(3))
        alpha.append(x%4*85)

for name in ['gradient.png','q60.jpg','q90.jpg','gradient.webp','alpha.webp']:
    transparent = name.startswith('alpha')
    pixels = decode(name,'1920x1080','rgba' if transparent else 'rgb')
    sample = alpha if transparent else expected
    assert len(pixels) == len(sample)
    errors = bytes(abs(a-b) for a,b in zip(pixels,sample))
    maximum = max(errors)
    mae = [sum(errors[i::3])/(1920*1080) for i in range(3)] if not transparent else []
    print(json.dumps(dict(name=name,size='1920x1080',max_error=maximum,mae_rgb=mae)))
    if name.endswith('.jpg'):
        assert maximum <= 16 and max(mae) <= 4
    else:
        assert maximum == 0
