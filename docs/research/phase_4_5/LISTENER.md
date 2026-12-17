# Listener footprint and lifetime review

**Execution-unverified by the specialist.** This is a static review of source and existing Phase 3 evidence during integration. The [milestone report](../PHASE_4_5_REPORT.md) records the lead's current checks and any changes following review.

## What grew

| Private working set | [3.1 minimal](../phase_3_1/idle.jsonl) | [3.2 minimal](../phase_3_2/resources.jsonl) | 3.2 tray |
| --- | ---: | ---: | ---: |
| Initial sample, KiB | 552 | 808 | 1,040 |
| Initial handles / threads | 53 / 4 | 88 / 4 | 130 / 4 |
| [Rest after real work](../PHASE_3_2_REPORT.md#process-costs), KiB | 404–588 | 812 | 1,012 |

These are different runs. The 3.1 rest window lasted five minutes after 100 requests. The 3.2 screen took ten observations after five requests. At initial registration the 3.2 minimal listener already used 256 KiB more than 3.1, with 35 more handles and equal thread counts. Its module list added apphelp, combase, MSCTF, msvcrt, RPCRT4 and uxtheme. Shell32 was absent from both minimal lists. A hidden window for settings, input services and configuration parsing are plausible contributors. Neither the counts nor the module names attribute private pages.

The [configuration loader](../../../src/config.rs) bounds input at 32 KiB. File bytes and parser storage die after parsing. The [listener](../../../src/bin/kirizen-listener.rs) only needs the binding, selected language, message state, optional tray, trusted worker path and at most one current capture child. It has no application thread dedicated to polling. A second sampled thread later in 3.2 cannot be attributed using counts alone. The older [thread check](../phase_3_1/thread-check.json) identifies an ntdll start address on a different process.

## Disabling the tray

Dropping the [tray](../../../src/tray.rs) requests icon removal, destroys the privately owned icon, frees the binding string and releases the acquired Shell DLL reference. Loader dependencies and allocations may remain in the process. The [3.2 settings probe](../phase_3_2/ui.jsonl) reached 1,380 KiB shortly after disabling it. That single observation cannot establish a leak or predict the settled value.

Keep the registration live while switching off the tray. Check the same PID and creation time, actual hotkey dispatch, settled private bytes, private working set, handles, loaded modules and CPU before and after the switch. Also measure a fresh minimal listener. If the owner needs a clean process, disable the tray, stop the listener after finishing captures and start it again through Settings. This preserves the configured chord on disk. While stopped the chord is available to other applications. A restart cannot guarantee uninterrupted reservation. Avoid automatic replacement, forced unloading or working-set trimming. If minimal mode exceeds budget, a message-only endpoint merits a measured trial with new endpoint lookup and Explorer broadcast tests.

## Session boundaries raised with the lead

- The previous-region request carries only four coordinates and a topology fingerprint. A fingerprint is a stale-layout check. Same-session Windows messages cannot prove the identity of the sender. Validate the listener installation before sharing geometry, bound waits, check every reply against the current desktop, preview before confirmation and discard the record on listener exit. Never retain a lasso's bounding rectangle as its masked selection.
- Quit should request closure of a matching child countdown as well as an overlay. A late launch can still outrun a bounded wait. Preserve outstanding save dialogs and unsaved editor documents. After the capture guard is released, a new hotkey should launch another capture while the original editor remains usable. Count that editor separately when reporting the aggregate live footprint.
