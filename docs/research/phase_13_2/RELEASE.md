## Kirizen 0.1.0 · Early access

Capture, annotate, redact and export screenshots locally. English and Russian are included. No account, telemetry or permanent background process required.

- **Windows 11 x64** · Extract the portable ZIP to a new trusted local folder. Open `kirizen-settings.exe` for the optional tour or `kirizen.exe` for capture. The listener is optional. Ctrl+Alt+F8 captures and Ctrl+Alt+F9 quits the listener. Windows controls Win+Shift+S. Print Screen is experimental.
- **Experimental Linux x86-64** · Extract the tar.xz and run `./check-runtime.sh` then `./kirizen --settings`. This download includes still-image tools only. It requires host GTK 3, XCB and compatible glibc (the build references GLIBC_2.39). Portal access, shortcuts, clipboard ownership and OCR depend on the session. Testing used WSL and Xvfb. Native desktop qualification is pending.
- **Verification** · Read the [verification guide](https://github.com/Mai-kun/Kirizen/blob/v0.1.0/docs/DISTRIBUTION.md#trust). Ed25519 signs the update manifest. Windows executables have no Authenticode signature. Respect OS warnings. Keep private 0.1.1 and 0.1.2 copies separate.
- **Privacy** · History and clipboard history or sync requests start off. Clipboard managers may keep copies. Updates default to manual. Enable automatic checks or unattended installation only if wanted. Exit other Kirizen processes before closing Settings to apply a verified update.

Windows recording requires Media Foundation. Auto encoding has stalled intermittently. Use software encoding where available. Hardware acceleration and sustained 60 FPS are unqualified. Controlled loopback evidence does not establish physical microphone or mixed-source reliability. Cursor exclusion can fail safely on multiple displays. Activation targets of 50 ms and 16.7 ms remain open.

Setup awaits an isolated installation lifecycle test. AppImage awaits runtime provenance and license materials. The full Linux recorder remains in source. Neither release includes a bundled multimedia codec stack. The [component inventory](https://github.com/Mai-kun/Kirizen/blob/v0.1.0/docs/research/phase_13_2/COMPONENTS.md) and attached notices describe dependency terms.
