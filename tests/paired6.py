"""Lead-only five alternating pairs of the unchanged indexed editor exercise."""
import argparse
import ctypes
import json
from pathlib import Path
import shutil
import editor45 as bench
from editor45 import a, check, gate, r, require, fg, position, user, wt


def run(folder):
    a.ensure_idle()
    require(not r.find(bench.EDITOR, None), "existing editor")
    cursor = wt.POINT()
    check(r.cursor(ctypes.byref(cursor)))
    with gate.install() as root:
        path = root / "снимок.png"
        image = bench.source(path)
        digest = r.digest(path)
        variants = {"45":a.ROOT/"target/control45", "6":a.BIN}
        logs = {}
        for v, source in variants.items():
            dest = folder / ("pairs"+v+".jsonl")
            logs[v] = dest
            with dest.open("x", encoding="utf-8") as out:
                print(json.dumps(dict(kind="host",freq=r.FREQ,sha256=r.digest(source/"kirizen.exe"),
                                      displays=r.monitor_details(),context=a.context())),file=out)
        try:
            for seq in range(5):
                lang, theme = ("russian","dark") if seq%2 else ("english","light")
                for v in list(variants)[::1 if not seq%2 else -1]:
                    shutil.copyfile(variants[v]/"kirizen.exe", a.APP)
                    (root/"settings.ini").write_text(
                        f"version=1\nlanguage={lang}\ntheme={theme}\naccent=14796c\naction=save\n"
                        "modifiers=3\nkey=119\nresident=false\ntray=false\nhints=true\n"
                        f"notifications=false\nanimations=false\nsound=false\ndirectory={root}\n",
                        encoding="utf-8")
                    row = dict(kind="editor",seq=seq,language=lang,theme=theme,status="failed")
                    try:
                        row["deferred_s"] = gate.quiet()
                        with a.covered(37,row) as scene:
                            check(position(scene.hwnd,-2,0,0,0,0,0x13))
                            require(fg()==scene.hwnd,"lost fixture")
                            row["before"] = a.system_times()
                            with r.spawn(a.APP,["--open", path],row) as (p,_):
                                bench.exercise(p,row,root,image)
                            row["after"] = a.system_times()
                            row["compiler_after"] = gate.compilers()
                        require(digest==r.digest(path) and not r.find(bench.EDITOR,None),"cleanup")
                        row["status"]="ok"
                    finally:
                        with logs[v].open("a",encoding="utf-8") as out:
                            print(json.dumps(row,separators=(",",":")),file=out)
        finally:
            user.SetCursorPos(cursor.x, cursor.y)
        for v, log in logs.items():
            print(v,bench.replay(log)["open_ms"])


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder",type=Path)
    run(parser.parse_args().folder)
