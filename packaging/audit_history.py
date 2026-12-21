"""Lead-only publication inventory. Print counts, never personal matches.
Run against all local refs. Any match requires review before publication."""
import collections
import json
from pathlib import Path
import re
import subprocess as sp

def git(*args):
    return sp.check_output(['git', *args])

def audit():
    tests = {
        "credential_pattern": rb'(?i)-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----|github_pat_[A-Za-z0-9_]{40,}|gh[pousr]_[A-Za-z0-9]{30,}|AKIA[A-Z0-9]{16}|eyJ[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}\.',
        "credential_assignment":rb'''(?i)(?:password|password_hash|secret|token|api_key)\s*[:=]\s*["'][^"' \r\n]{10,}''',
        "private_paths":rb'(?i)(?:[A-Z]:[\\/]+(?:Users|Projects|Documents and Settings)[\\/]+|/home/[a-zA-Z0-9_.-]+/|/mnt/[a-z]/Projects/)',
        "account_names":rb'(?i)\b[a-zA-Z0-9_.-]+@|(?:Users[\\/]+|/home/)[a-zA-Z0-9_.-]+\b',
        "hardware_or_session":rb'(?i)adapter_luid|VEN_[A-F0-9]{4}|device_instance|pci[\\#]|monitor_identity|gpu_percent_mib',
        "clipboard_evidence":rb'(?i)clipboard_(?:read|data|series|content|text)|CF_UNICODETEXT',
        "mail_address":rb'[\w.+-]+@[\w-]+\.[A-Za-z]{2,}',
    }
    scans={k:re.compile(v) for k,v in tests.items()}
    objects=git('rev-list','--objects','--all').splitlines()
    p=sp.Popen(['git','cat-file','--batch'],stdin=sp.PIPE,stdout=sp.PIPE)
    counts=collections.Counter()
    for entry in objects:
        oid,_,name=entry.partition(b' ')
        p.stdin.write(oid+b'\n')
        p.stdin.flush()
        _,kind,size=p.stdout.readline().split()
        content=p.stdout.read(int(size))
        assert p.stdout.read(1)==b'\n'
        counts[kind.decode()]+=1
        if kind==b'blob':
            if re.search(rb'(?i)\.(?:png|jpe?g|gif|webp|bmp|mp4|wav|avi|mkv|ogg|ico)$',name):
                counts['media_requires_individual_review']+=1
            if re.search(rb'(?i)\.(?:key|pfx|p12|env|zip|7z|ini|dmp|etl|pem)$',name):
                counts['restricted_extension']+=1
        if kind in (b'blob',b'commit',b'tag',b'tree'):
            for key,pattern in scans.items():
                if pattern.search(content) or pattern.search(name):
                    counts[key]+=1
    p.stdin.close()
    assert p.wait()==0
    return dict(head=git('rev-parse','HEAD').decode().strip(),objects=len(objects),
                identities=len(set(git('log','--all','--format=%an <%ae>%n%cn <%ce>').splitlines())),
                classifications={k:counts[k] for k in sorted(set(counts)|set(tests))})
if __name__=='__main__':
    print(json.dumps(audit(),indent=2))
