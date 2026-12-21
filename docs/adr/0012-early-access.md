# 0012 · First public version and trust boundaries

**Accepted owner decisions** for version numbering, installer choice, consent and publication gates. Implementation and qualification limits are tracked in [the matrix](../research/phase_13/MATRIX.md).

## Canonical history

The owner selected one canonical Git repository. The [Phase 13.1 rewrite](../research/PHASE_13_1_HISTORY.md) keeps the development sequence, original dates and project authorship. Local tool checkpoints and private backup refs must never become release refs. Compare the object database with the intended branch before any publication. Preserve old package manifests offline. Version equality alone cannot identify rebuilt artifacts.

## Version and installation

Reserve v0.1.0 for the first early-access release. The older *private channel* builds called 0.1.1 and 0.1.2 retain their version numbers, directories and reference manifests. Never order them into this public release stream. Avoid reusing those tags for public packages. An existing user can evaluate the portable copy in a new directory without replacing their installation or preferences.

The owner chose bilingual Inno Setup instead of Windows Installer for this audience. Use a separate stable AppId, per-user by default, and native elevation only on explicit all-user installation. The compiler stays outside the product. Keep historical MSI recipes and evidence locally. Avoid startup replay and do not automate the replacement of a private install. See [distribution](../DISTRIBUTION.md).

## Preferences and clipboard

Settings owns setup and update discovery. Missing preferences start setup when Settings opens. Treat pre-wizard preferences as already configured. On Windows retain immediate 24-bit CF_DIB. The default privacy marker excludes monitor processing. If either history or sync is allowed, send both independent DWORDs instead. The controls express intent to Windows. They cannot control another manager. Keep text excluded. Revisit additional image formats after evidence of interoperability need, effective memory limits and alpha handling. Prefer PNG files where transparency matters.

The owner requested a separate opt-in Print Screen binding. Use an extra MOD_NOREPEAT registration only while the listener runs. Treat it as experimental and advise disabling the Windows snipping preference manually first. See the [implementation survey](../WINDOWS_SHORTCUTS.md). Avoid reserved Windows key takeover. [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey) does not give a background listener guaranteed exclusive control of Print Screen or Windows combinations. Foreground-specific precedence is insufficient. A hook would observe unrelated keys and could race system shortcuts. No interception, remapping, registry override or Snipping Tool change. Reset releases Kirizen's own binding by stopping the running listener on apply. Sign-in remains independent.

## Updates

Manual is the default. Either opted-in automatic policy permits a check on opening previously configured Settings. Unattended installation additionally needs explicit informed opt-in. A stored preference never replaces package authentication. The [release listing](https://docs.github.com/en/rest/releases/releases#list-releases) includes prereleases. Filter by exact channel, SemVer precedence, platform, packaging and uploaded asset name. Reject incomplete pages and exclude private versions. Limit response size, time and destinations. Display only plain-text excerpts. Treat every response as untrusted.

No production publisher key, authenticated channel or qualified install recovery exists. Keep all downloads and installation disabled. The offline rehearsal signs disposable metadata and uses isolated sample files. Neither this test identity nor a checksum distributed beside an artifact is a production trust root. Before enablement require a reviewed identity, key rotation and rollback policy, signed catalog freshness, a second byte check at use, idle arbitration across all affected processes, per-format recovery tests and explicit elevation where applicable. Keep user-owned data outside executable replacement. Authenticode and OS reputation are independent.
