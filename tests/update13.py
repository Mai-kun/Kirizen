"""Settings release discovery refusal. No real release, proxy forward or clipboard.
Use a fresh disposable profile and one process-local loopback proxy which only
refuses CONNECT. No private traffic, headers, cookies or HTTP bodies are logged.
"""
import argparse
import ctypes as c
from ctypes import wintypes as wt
import os
from pathlib import Path
import socket
import time
from unittest.mock import patch

from setup13 import a, check, session, gate, enabled, r, user, require, until, png, render, verify

def refusal(listener, ui, policy, attempt):
    with listener.accept()[0] as conn:
        conn.settimeout(4)
        buf=b''
        while b'\r\n' not in buf and len(buf)<4096:
            chunk=conn.recv(512)
            require(bool(chunk), "request ended")
            buf+=chunk
        require(buf.split(b'\r\n')[0]==b'CONNECT api.github.com:443 HTTP/1.1',"unexpected destination")
        conn.sendall(b'HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n')
    h=a.dialog(ui.p,"Kirizen")
    until(lambda:a.fg()==h,"error not visible")
    time.sleep(.28)
    rgb=render(ui.p,h,minimum=(160,65))
    image=ui.folder/f"refused-{policy}-{attempt}.png"
    png(image,rgb)
    verify(image,rgb[:,:,::-1])
    a.command(ui.p,h,1)
    until(lambda: a.fg()==ui.h and enabled(ui.h), "did not return to Settings")

def run(folder):
    a.ensure_idle()
    folder.mkdir()
    with socket.socket() as proxy, (folder/'offline.jsonl').open('x') as log:
        proxy.bind(('127.0.0.1',0))
        proxy.listen(2)
        endpoint=f"http://127.0.0.1:{proxy.getsockname()[1]}"
        with gate.install() as root, patch.dict(os.environ,https_proxy=endpoint,all_proxy=endpoint,no_proxy=''):
            for policy in (0,1,2):
                profile=root/'settings.ini'
                raw=(f"version=1\nlanguage=english\ntheme=dark\naccent=14796c\naction=save\n"
                     "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\n"
                     f"notifications=false\nanimations=false\nsound=false\ndirectory=\nupdates={policy}\n").encode()
                profile.write_bytes(raw)
                with session(root,folder,log,f'policy-{policy}') as ui:
                    if policy==0:
                        proxy.settimeout(.75)
                        try:
                            proxy.accept()[0].close()
                        except TimeoutError:
                            pass
                        else:
                            raise RuntimeError("unrequested connection")
                    for attempt in range(2 if policy==0 else 1):
                        if policy==0:
                            a.command(ui.p,ui.h,105)
                            ui.control(171)
                            a.command(ui.p,ui.h,171)
                        proxy.settimeout(6)
                        refusal(proxy,ui,policy,attempt)
                    ui.row.update(policy=policy,refused=True)
                    require(profile.read_bytes()==raw,"preferences changed")
                    ui.press(27)

if __name__=='__main__':
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument('folder',type=Path)
    point=wt.POINT()
    check(r.cursor(c.byref(point)))
    try:
        run(args.parse_args().folder.resolve())
    finally:
        user.SetCursorPos(point.x,point.y)
