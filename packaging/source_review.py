"""Produce a local review tree from explicit Git objects. No .git or old evidence.
This deliberately does not create a repository, sign, publish or assert safety.
Call from the project root with a new, trusted destination outside the checkout.
"""
from pathlib import Path
import argparse
import hashlib
import re
import subprocess as sp
import zipfile

ROOT_FILES = {
    "build.rs", "Cargo.toml", "Cargo.lock", "src/release-1.der", "docs/research/release_0_1_1/update.json", "LICENSE", "THIRD_PARTY_NOTICES.txt",
    "README.md", "README.ru.md", "SECURITY.md", "CONTRIBUTING.md", "CHANGELOG.md",
    "experiments/region/src/image.rs", "docs/WINDOWS_SHORTCUTS.md",
    "packaging/kirizen.iss", "packaging/kirizen.ico", "packaging/USAGE.md",
    "packaging/binary_privacy.py", "packaging/test_privacy.py", "packaging/candidate.py", "packaging/test_integrity.py",
    "packaging/test_update.py", "packaging/rehearse_update.py",
}
def selected(name):
    if name in ROOT_FILES:
        return True
    folder,ext=name.split('/')[0],Path(name).suffix
    return ext in {'src':{'.rs'},'tests':{'.rs'},'.github':{'.md','.yml'},
                   'linux':{'.c','.h','.rs','.sh','.py','.md','.svg','.desktop'}}.get(folder,set()) or name=='linux/AppRun' or name in ('docs/screenshots/setup.png','docs/screenshots/setup-ru.png')


def git(*args):
    return sp.check_output(['git', *args])


def collect(head):
    result={}
    for item in git('ls-tree','-rz','--full-tree',head).split(b'\0'):
        if not item:
            continue
        meta,key=item.split(b'\t',1)
        mode,kind,oid=meta.split()
        name=key.decode('utf8')
        if not selected(name):
            continue
        if mode not in (b'100644', b'100755') or kind!=b'blob' or '..' in name.split('/'):
            raise ValueError(name)
        result[name]=(oid,mode)
    if ROOT_FILES-set(result):
        raise ValueError(ROOT_FILES-set(result))
    return result


def review(out):
    head=git('rev-parse','HEAD').strip().decode()
    files=collect(head)
    with zipfile.ZipFile(out,'x',zipfile.ZIP_DEFLATED) as z:
        for name,(oid,mode) in files.items():
            raw=git('cat-file','blob',oid)
            if re.search(rb'(?i)-----BEGIN (?:\w+ )?PRIVATE KEY-----|github_pat_[A-Za-z0-9_]{40,}|gh[pousr]_[A-Za-z0-9]{30,}|[A-Z]:[\\/]+(?:Users|Projects)[\\/]+|/home/[a-zA-Z0-9_.-]+/',raw):
                raise ValueError(name)
            info=zipfile.ZipInfo(name)
            info.create_system=3
            info.external_attr=int(mode,8)<<16
            z.writestr(info,raw,zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(out) as z:
        if z.testzip() is not None or z.namelist()!=list(files):
            raise ValueError('archive membership')
        for name,(oid,_) in files.items():
            raw=z.read(name)
            if hashlib.sha1(b'blob '+str(len(raw)).encode()+b'\0'+raw).hexdigest().encode()!=oid:
                raise ValueError(name)
    print(head,len(files),'candidate blobs. Review links, CI and media. Use the audited development branch for publication.')


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('destination',type=Path)
    opt=parser.parse_args()
    if opt.destination.resolve().is_relative_to(Path.cwd()):
        parser.error('Choose an external path')
    review(opt.destination)
