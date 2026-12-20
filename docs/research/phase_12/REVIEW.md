# Phase 12 independent Linux review

Static inspection of the integrated worktree. **Execution-unverified.** The reviewer ran no builds, checks or fixtures. [Earlier evidence](../phase_9_11/REVIEW.md) establishes the previous fixture scope only.

## Findings sent to integration

* **Stop during Pulse setup.** In the reviewed `engine.c`, Stop could arrive after the check preceding `audio_start`. In `audio.c`, endpoint discovery and setup could then finish and uncork a previously authorized source even after Stop. Check the cancellation flag during setup and immediately before uncorking each input. Tear down partially opened streams on cancellation. Exercise cancellation before the first frame and on resume. This is a timing finding from source inspection. No microphone was sampled.
* `kz.h` declared `pipe_alive` twice. Keep one declaration.

## Ownership and residual risks

* `core.rs` and `kz.h` agree on x86-64 structure sizes and pixel pointer offset. Rust owns each opaque document. The C caller must supply real initialized allocations of the stated lengths and a live, exclusive handle for mutation. Packed extents and point counts are checked. The editor uses a separate Cairo preview and clipboard offers own copied pixbuf or text data. No Rust pixel view is needed by the clipboard callback. Unexpected Rust panics at the C boundary terminate the process.
* GTK holds the recorder panel on its main thread. The worker borrows the job, path and device IDs through join. The setup dialog records the microphone ID without recording consent. Endpoint selection is checked against role, name and current index before uncorking. Real endpoint changes, timing and simultaneous devices still require native evidence.
* The key and screen grants use distinct D-Bus connections. Shortcut loss switches the recording panel to local control. The worker checks portal liveness while paused. PipeWire callback data is copied before returning the producer buffer. The queue retains one pending frame. A quiet stream must refresh or the recorder withholds publication. On damage-driven sources a legitimate static scene can therefore fail conservatively. Native grant, revocation and reacquisition behavior remains open.
* Image publication pins parent directories and links the open inode without replacement. Recorder publication also uses the open descriptor, but the initial recorder stage uses a resolved directory name. Stage identity checks and unlink remain separate operations. Use trusted local destination directories with cooperating writers. Preserve nonempty failed recordings. No universal hostile-directory guarantee.
* Settings snapshots are compared under a directory lock. History rechecks opt-in before storing and checks the private store identity. Disabling storage leaves existing items intact. A desktop clipboard manager or screenshot portal can retain separate copies beyond Kirizen's control.

**Integration follow-up from the lead.** The worker now pins the stage directory through the Rust bridge. It opens and cleans the stage through that descriptor. The separate check and unlink remain a trust boundary. Stop is sampled during setup, including before uncork. The redundant declaration is removed. See the [subsequent review](LINUX_EVIDENCE.md) and [lead's findings](../FINAL_HARDENING_REPORT.md).
