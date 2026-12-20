"""Best-effort PDH observation. Only retain counters attributed to this child."""
import ctypes as c
from ctypes.wintypes import DWORD, HANDLE
import time

from counters import Item, pdh


class Engines:
    def __init__(self, process, row):
        self.process, self.row = process, row
        self.query, self.counter = HANDLE(), HANDLE()
        self.next = time.monotonic() + 1
        self.prefix = f'pid_{process.pid}_'
        self.row['gpu_samples'] = []
        self.ready = not pdh.PdhOpenQueryW(None, 0, c.byref(self.query)) and not (
            pdh.PdhAddEnglishCounterW(self.query, r'\GPU Engine(*)\Utilization Percentage',
                                      0, c.byref(self.counter)) or pdh.PdhCollectQueryData(self.query))

    def sample(self):
        if not self.ready or time.monotonic() < self.next:
            return
        start = time.monotonic()
        self.next = start + 1
        size, count = DWORD(), DWORD()
        def fetch(storage):
            return pdh.PdhGetFormattedCounterArrayW(
                self.counter, 0x200, c.byref(size), c.byref(count), storage)
        if pdh.PdhCollectQueryData(self.query) or fetch(None) & 0xffffffff != 0x800007d2:
            return
        if not 0 < size.value < 16_777_216:
            return
        buffer = c.create_string_buffer(size.value)
        if fetch(buffer) or count.value*c.sizeof(Item)>len(buffer) or self.process.poll() is not None:
            return
        maxima = {}
        for item in c.cast(buffer,c.POINTER(Item))[:count.value]:
            if item.value.status not in (0,1) or not item.name.startswith(self.prefix):
                continue
            category = item.name.split('_engtype_')[-1]
            if category in ('3D','Copy','VideoEncode','VideoProcessing','Compute','VideoDecode'):
                maxima[category] = round(max(maxima.get(category,0),item.value.value),3)
        self.row['gpu_samples'].append(dict(max_pct=maxima,observer_ms=round((time.monotonic()-start)*1000,2)))

    def close(self):
        if self.query:
            pdh.PdhCloseQuery(self.query)
            self.query = HANDLE()
