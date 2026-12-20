# Linux 0.1.2 evidence review

**Static review, execution-unverified by the reviewer.** The lead supplied the WSL logs below. This review follows the [earlier findings](REVIEW.md) through the recorder changes in `a2ea127`. Package checks are separate.

## Failure and retest

The [first Xvfb run](linux/initial-failure.txt) failed a combined assertion that neither the destination nor any incomplete file existed. The traceback alone cannot identify which file remained. The earlier worker wrote a container header before checking the first frame. Its stale-topology case could leave a nonempty stage that a later UI check would find.

The [worker](../../../linux/engine.c) now validates the first frame and checks Stop before opening the encoder. [Smoke](../../../linux/smoke.py) checks for residue immediately after the [worker fixture](../../../linux/worker_test.c). The [retest](linux/xvfb.txt) passed with Stop already set, stale topology, a symlinked parent and a destination collision. Separate decodes of the **same** 160 × 120 H.264 recording before and after the collision each yielded 24 frames and a 0.800 s track. The fixture sampled background luma.

## Scope of the passing checks

* The [release log](linux/build.txt) records 44 Rust tests and a separate run of all four ignored profiles. The [C declarations](../../../linux/kz.h) and [Rust bridge](../../../linux/core.rs) agree on packed frame lengths and x86-64 layout assertions. Tests rejected mismatched lengths and invalid handles represented by null. Callers still own pointer validity and must reacquire views after mutation.
* Synthetic one-second clips omitted slot 3. The [decoder](../../../linux/media_test.c) checked timestamps and pixel markers in 29 and 59 MP4 frames and nine GIF frames. The first MP4 also yielded 48,128 stereo sample frames at 48 kHz with 1 and 2 kHz tones. These are codec fixtures. [Injected PipeWire states](../../../linux/pipe_test.c) covered identical fresh pixels, timeout, disconnection and pause without a portal grant.
* Isolated Xvfb covered RGB and alpha output, live clipboard transfer, history retention and opt-out, listener recall, recorder shortcut conflict, countdown cancellation and global pause, resume, stop and release. The separate UI recording passed MP4 byte-marker checks only. The session exposed no Pulse inputs or OCR engine.

## Remaining boundaries

* [Audio setup](../../../linux/audio.c) checks Stop around dispatch and before each uncork, rechecks stream identity and releases partial state. The mixer fixture supplies a pre-set Stop. Mid-setup and resume races remain untested. In the reviewed worker, Stop overlapping a genuine setup failure on resume can mask that failure and allow the prior segment to finalize.
* Recorder creation and cleanup use a pinned parent. [Publication](../../../linux/output.rs) reopens the destination parent and links the open inode without replacement. Moved-parent and extra-link tests exercise image stages. Cleanup still checks identity separately from unlink. A stop after header creation can leave a sensitive incomplete file.
* Native X11 and Wayland, real grants and revocation, hardware audio, FUSE, distribution compatibility and sustained performance remain unqualified. See the [capability matrix](MATRIX.md).

**Lead follow-up at 4f13bbb.** The recorder now refuses publication for an audio setup error even with Stop pending. The [Xvfb regression](linux/resume.txt) linked synthetic audio wrappers only in the worker test, accepted silent audio before pause, then injected a failing reopen with concurrent Stop. No final destination appeared. The [final build](linux/gate.txt) replaces the earlier recorder identity. Actual Pulse timing and the small race after dispatching an individual native call still need real-device testing.
