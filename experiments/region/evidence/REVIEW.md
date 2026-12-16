# Independent evidence review · Phase 1.3

## What I checked

I wrote the [input and reference probes](../reference.py) and [offline auditor](../audit.py). The lead controlled the desktop and built the subjects. I replayed the 11 main studies below, then read the JSONL separately with standard-library Python to recompute paired differences, boundary times, CPU deltas and failure counts. This checks recorded evidence from one host. The discarded desktop pixels cannot be inspected again.

All 11 studies identify worker SHA-256 prefix `2aa2626c37`. The registered listener prefix was `0ba3303d67`. Any later build or supplemental checks belong to a separate stratum. Run `python -B audit.py --summary evidence/summary.json` from the package directory against the saved [summary](summary.json). The main set matched 224 independent distributions plus group counts and target numerators.

- **306 trial rows** include 299 successes, one fixture error and six timeouts. This includes the ten reference attempts and one expected controlled crash. Earlier partial files count toward the totals.
- **306 distinct process identities** is a separate count. It includes 295 launched Kirizen trial workers, seven registered listeners, the rejected listener, the rejected second session and two roles during active shutdown. The uncovered fixture launched no worker. The ten reference rows use external events only.
- All 291 instrumented worker trial results recorded zero full-source mismatches. All 143 recorded crops matched the indexed pattern. The source check infers the index from the first pixel. External markers use the requested index. Fourteen initial and fourteen selected full-image checks independently matched. No-argument launches have no internal verdict.

## Baseline and optimization

[Baseline](base.jsonl) passed 4/4. The first request took 807.433 ms to main, including 788.986 ms in the launch wrapper. The first SSD copy in [storage](storage.jsonl) took 901.572 ms, including 878.627 ms in launch. The ten storage attempts all succeeded. The five pairs include the SSD copy's first execution, with executable bytes already read for hashing. There is no cold-cache or hardware attribution. A later unchanged worker in continuation sequence 55 took 1,119.701 ms to main despite an 11.378 ms launch bracket. Launch call time alone misses this stall.

[Screening](screen.jsonl) had 30 rotating triples, all successful. Medians in milliseconds use nearest rank. Host CPU busy was about 96% across this batch.

| Variant | Frozen transfer | Dim end to window start | Down receipt to first changed return | Request to observed edge |
| --- | ---: | ---: | ---: | ---: |
| Full copies | 11.548 | 11.057 | 4.936 | 210.937 |
| Copied source, incremental composition | 12.077 | 0.100 | 2.456 | 212.443 |
| Retained DIB, incremental composition | 0.006 | 0.091 | 2.631 | 190.635 |

Within triples the retained DIB beat the full baseline on 19/30 observed responses, with a median reduction of 13.854 ms. The localized transfer and composition benefits are clearer than the noisy total. The copied-source intermediate did not improve the unpaired response median. Matched reverse-drag diagnostics showed private worker residency of 51,044,352 bytes in baseline and 34,418,688 in [direct checks](check.jsonl). The retained DIB still spent median 49.550 ms in BitBlt and 33.364 ms between show and submission during screening.

## Readiness, correctness and operating modes

The first submission marker was at least 92.952 ms after request across the 291 instrumented trial results. The fastest of 289 successful Kirizen response observations took 119.272 ms. **Zero met 50 ms or 16.7 ms.** Full-image validation, delays and injected moves extend some observations intentionally. Even the earliest measured submission missed both objectives. No claim follows about exact optical scanout, physical input or transient flash. GDI desktop observations and capture also share a potential common source of error.

[Direct checks](check.jsonl) passed 15/15, including reverse seam, one pixel, frozen source after scene change, keyboard routing, focus loss and one invalidation repaint. Both capture-flag settings matched the opaque layered test. This does not establish translucent-window fidelity. Posted cancellation and display messages do not reproduce physical topology or capture ownership changes. [Shell](shell.jsonl) passed one external manual-style launch. A separate active shutdown canceled its identified worker before listener exit. [Resident checks](resident.jsonl) passed 6/6 including a busy response and recovery after forced worker exit 43. Registration collision and missing sibling controls were separate.

[Modes](modes.jsonl) and [continuation](continuation.jsonl) cover the 60 scheduled slots once, at about 98% and 95% host busy. B sequence 11 stopped before launch on an uncovered fixture. B sequence 23 timed out, recorded forced cleanup and exited with code 1 without a worker report. Count both against B. Natural Mode B completion remains partially verified.

| Activation to observed edge | Successful / scheduled | p50 ms |
| --- | ---: | ---: |
| A after visible sample | 20/20 | 183.737 |
| B after visible sample | 18/20 | 195.276 |
| A early foreground probe | 10/10 | 160.776 |
| B early foreground probe | 10/10 | 163.428 |

Early injection preceded submission in 9/10 per mode. The listener was present but uninvolved during paired B trials. Across 28 complete pairs A won 11, and median A minus B was +2.255 ms. A reliable speed advantage for either mode is unresolved.

## Listener recovery

[Qualification](qualify.jsonl) had 100/100 real requests with 50 confirmations and 50 cancellations. Early input preceded submission in all 25 early requests. Their median response was 145.972 ms versus 154.210 ms for the 75 visibility-first requests. Ten active sequential samples showed combined private WS of 35,016,704–35,033,088 bytes. GPU counters were unavailable. Sampling cannot capture every peak.

| 1 Hz series after 30 s settling | Duration | Private WS range | ≤1 MiB | Handles | CPU ms | Cycle delta |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Before | 300.006 s | 508–528 KiB | 301/301 | 53 | 0 | 722,584 |
| After | 300.005 s | 568–588 KiB | 301/301 | 58 | 15.625 | 952,695 |

Both counter paths agreed for all 602 samples. This single listener met the sampled limit. The five extra handles and 60 KiB median rise merit longer trend checks. All ten active listener samples had 60 handles. Thread count rose from one to two around process ages 300.3 and 600.7 s, with extra start addresses mapped to ntdll.dll. This does not identify a scheduler cause or prove absence of periodic wakeups. The idle windows had roughly 57% and 73% system busy time.

## Snipping Tool

Both applications received SendInput hotkeys, identical indexed paired scenes, a primary-display drag and Escape before button release. The common external check required a dimmed exterior across both displays and two exact source matches inside the selection. Reference dimming allowed a black blend retaining 10–96% with four levels of channel tolerance. All twenty trials observed a dimmed state, sent Escape and confirmed restored scene markers.

- [Pairs 0–2](pilot.jsonl) used one move after delays of 0, 4 and 8 ms. Kirizen passed 3/3 with median 236.402 ms to observed response. Snipping Tool timed out on 3/3 strict response checks.
- [Pairs 3–9](pilot2.jsonl) prepositioned the pointer, varied post-dim delays from 0 to 160 ms and added two intermediate moves with three 12 ms waits. Kirizen passed 7/7. Snipping Tool passed 5/7. In pairs 3 and 4 its last two interior points were both within two levels but neither matched exactly. A timeout does not prove missed input.
- For the five matched successes only, trigger-to-response median and range were 318.527 ms (237.438–387.624) for Kirizen and 557.735 ms (535.249–659.544) for Snipping Tool. These timings include scheduled delays and GDI sampling. Different rendering, unknown residency, diagnostic changes and five unmatched reference results make a general speedup claim inconclusive.

Retain the integrated DIB and separate event-driven listener as experimental controls. The data support reduced copying and bounded listener residency. They leave production architecture, interaction targets and ordinary cleanup under stalls open.

## Supplemental release check

Worker `2d7298b1e4` is a separate build. [Final](final.jsonl) passed 13/15 Mode B checks, including eight exact initial and selected full-screen comparisons and seven exact crops. First observed launch reached main in 617.586 ms, with 603.423 ms in the launch bracket. All 15 primary workers exited with code zero. The duplicate-control child reported busy, but the input guard interrupted both the remaining duplicate interaction and the no-argument confirmation. The [partial follow-up](last.jsonl) recorded one more held-input error before launch. These three errors remain in the denominator. The final image has no verified no-argument confirmation or repeated listener qualification.

The regenerated summary and offline audit agree across all 13 files on 322 trial rows (312 successful, four errors and six timeouts), 322 distinct process identities including controls, and 284 checked distributions. The two supplemental files do not change the main study's performance or idle results.
