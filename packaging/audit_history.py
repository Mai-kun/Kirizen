"""Lead-only publication inventory. Print counts, never personal matches.
Include stored objects outside ref walks. Classify results before publication.
This inventory cannot certify a history or inspect pixels and nested payloads."""
import collections
import json
from pathlib import Path
import re
import subprocess as sp

def git(*args):
    return sp.check_output(['git', '--no-replace-objects', *args])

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
    scans = {name: re.compile(pattern) for name, pattern in tests.items()}
    objects = {
        row.partition(b' ')[0]: row.partition(b' ')[2]
        for row in git('rev-list', '--objects', '--all').splitlines()
    }
    refs = git('for-each-ref', '--format=%(refname)').splitlines()
    counts = collections.Counter()
    seen = set()
    with sp.Popen(['git', '--no-replace-objects', 'cat-file', '--batch-all-objects',
                   '--unordered', '--batch'], stdout=sp.PIPE) as stream:
        while header := stream.stdout.readline():
            oid, kind, size = header.split()
            content = stream.stdout.read(int(size))
            if len(content) != int(size) or stream.stdout.read(1) != b'\n':
                raise ValueError('Truncated object stream')
            name = objects.get(oid, b'')
            seen.add(oid)
            counts[kind.decode()] += 1
            if kind == b'blob':
                if re.search(rb'(?i)\.(?:png|jpe?g|gif|webp|bmp|mp4|wav|avi|mkv|ogg|ico)$', name):
                    counts['media_requires_individual_review'] += 1
                if re.search(rb'(?i)\.(?:key|pfx|p12|env|zip|7z|ini|dmp|etl|pem)$', name):
                    counts['restricted_extension'] += 1
                if content.startswith((b'PK\x03\x04', b'7z\xbc\xaf', b'\x1f\x8b', b'\xfd7zXZ')):
                    counts['archive_requires_individual_review'] += 1
                if content.startswith(b'version https://git-lfs.github.com/spec/'):
                    counts['lfs_pointer'] += 1
            for key, pattern in scans.items():
                if pattern.search(content) or pattern.search(name):
                    counts[key] += 1
    if stream.returncode or objects.keys() - seen:
        raise ValueError('Incomplete object inventory')
    log = git('reflog', 'show', '--all', '--format=%H').splitlines()
    git_dir = Path(git('rev-parse', '--git-common-dir').decode().strip())
    return dict(
        head=git('rev-parse', 'HEAD').decode().strip(),
        objects=len(seen),
        outside_refs=len(seen - objects.keys()),
        refs=len(refs),
        other_refs=sum(not ref.startswith((b'refs/heads/', b'refs/tags/')) for ref in refs),
        reflog_entries=len(log),
        reflog_tips_outside_refs=len(set(log) - objects.keys()),
        local_lfs_store=(git_dir / 'lfs' / 'objects').exists(),
        identities=len(set(git('log', '--all', '--format=%an <%ae>%n%cn <%ce>').splitlines())),
        classifications={k: counts[k] for k in sorted(set(counts) | set(tests))},
    )


if __name__ == '__main__':
    print(json.dumps(audit(), indent=2))
