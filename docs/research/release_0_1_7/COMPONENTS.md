# Kirizen 0.1.7 component distribution inventory

See the [Windows inventory](manifest.json) and [signed catalog](update.json). Both packages include the recorder. Download release-metadata.zip for the full attribution and runtime notices. The [Linux inventory](../release_0_1_6/COMPONENTS.md) remains at v0.1.6.

The [CycloneDX inventory](../phase_13_2/cargo.cdx.json) covers all 61 externally sourced lockfile pairs, including non-shipping targets and build tools. The Windows programs use rustc 1.100.1, commit 20ddd0171. Distribute the toolchain's COPYRIGHT-library.html alongside the release for incorporated runtime notices. The package notices cover locked dependencies. Official [Rust sources](https://github.com/rust-lang/rust/tree/1.100.1) provide the toolchain license files. No Rust compiler is shipped.

## What each recipient gets

| Asset under the `kirizen-0.1.7-` prefix | Product payload | Other executable content |
| --- | --- | --- |
| [windows-x64-portable.zip](../../../packaging/candidate.py) | `kirizen.exe`, `kirizen-settings.exe`, `kirizen-listener.exe`, `kirizen-recorder.exe`, usage guide, license, notices and empty `kirizen.portable` | None in the reviewed recipe |
| [windows-x64-manual-setup.exe](../../../packaging/kirizen.iss) | Same programs and documents, installed without the portable marker | Inno Setup loader, setup and uninstaller, English and Russian UI, compression support and project icon |

Keep the [MIT license](../../../LICENSE) with **Copyright (c) 2026 Mai-kun** and [third-party notices](../../../THIRD_PARTY_NOTICES.txt) with every payload. Publish source with the same attribution. The source recipes reference external tools and operating system APIs. No need to redistribute the build toolchain, historical MSI, host fonts, OCR data, graphics drivers or code signing secrets. Source availability does not require distribution of a particular compiled artifact.

## Rust components

The [lockfile](../../../Cargo.lock) supplies crates.io origins and exact registry checksums for 61 external name/version pairs. The [earlier CycloneDX inventory](../phase_13/cargo.cdx.json) covers the 43 pairs before adding ring and its dependencies. The updater also takes a direct dependency on the existing flate2 with zlib-rs. Retrieve each original source archive at `https://static.crates.io/crates/NAME/NAME-VERSION.crate` and compare the lock checksum. Default Rust linkage incorporates used code into the programs. This inventory includes build dependencies and eliminated code conservatively.

| Component group and version | Where used | License selection and action |
| --- | --- | --- |
| png 0.18.1, bitflags 2.13.2, crc32fast 1.5.6, cfg-if 1.0.5, fdeflate 0.3.7, flate2 1.1.11, miniz_oxide 0.8.9 and 0.9.1, adler2 2.0.1, simd-adler32 0.3.10 | Image and compression dependency graph | MIT option, retain copyright and permission texts |
| zlib-rs 0.6.9 | Compression | Zlib, retain original source notice, identify altered versions and respect authorship |
| image-webp 0.2.5, byteorder-lite 0.1.0, quick-error 2.0.1 | Image encoding | MIT option, retain attribution and permission |
| jpeg-encoder 0.7.1 | JPEG | Keep MIT and IJG terms and the Independent JPEG Group acknowledgment in the distributed documentation. Do not use contributors' names for promotion |
| semver 1.0.28, serde_json 1.0.157, serde 1.0.230, serde_core 1.0.230, itoa 1.0.19, memchr 2.8.4, zmij 1.0.23 | Version and JSON handling | MIT option, retain attribution and permission |
| gif 0.14.2, color_quant 1.1.0, weezl 0.1.12 | Windows GIF | MIT option, retain attribution and permission |
| windows 0.62.2, windows-sys 0.61.2, windows-core 0.62.2, windows-collections 0.3.2, windows-future 0.3.2, windows-link 0.2.1, windows-numerics 0.3.1, windows-result 0.4.1, windows-strings 0.5.1, windows-threading 0.2.1 | Windows bindings and helpers | MIT option, retain Microsoft notices |
| windows-implement 0.60.2, windows-interface 0.59.3, serde_derive 1.0.230, quote 1.0.47, proc-macro2 1.0.107, syn 2.0.119 and 3.0.10 | Macro and build inputs when enabled | MIT option, preserve notices |
| unicode-ident 1.0.27 | Identifier tables | MIT plus Unicode v3, retain both texts |
| [ring 0.17.14](https://docs.rs/crate/ring/0.17.14/source/LICENSE) | Ed25519 verification, including statically linked native routines where retained | Apache-2.0 and ISC. Include LICENSE-BoringSSL and LICENSE-other-bits. Retain the vendored once_cell license, attribution and applicable source notices. Mark changes to upstream files |
| untrusted 0.9.0 | Parser for ring | ISC, retain copyright and permission from src/lib.rs |
| getrandom 0.2.17, libc 0.2.191 | OS interface dependency of ring, libc bindings on Unix | MIT option, retain copyright and permission. The Rust libc crate is distinct from the host C runtime |
| cc 1.14.0, find-msvc-tools 0.1.18, shlex 2.0.1 | Build inputs for ring | MIT option, retain copyright and permission |
| wasi 0.11.1+wasi-snapshot-preview1 | WASI dependency of getrandom, outside both x64 targets | MIT option if copied |
| windows-sys 0.52.0, windows-targets 0.52.6 and its eight windows_ import crates 0.52.6 (aarch64_gnullvm, aarch64_msvc, i686_gnu, i686_gnullvm, i686_msvc, x86_64_gnu, x86_64_gnullvm, x86_64_msvc) | ring's Windows ARM64 dependency branch, outside both x64 targets | MIT option if copied, retain Microsoft notices |

The root Cargo inventory excludes compiler-supplied runtime objects. Match the actual toolchain to [Rust's licensing inventory](https://github.com/rust-lang/rust/blob/master/COPYRIGHT). Preserve the applicable standard library MIT or Apache-2.0 notices and separate terms for incorporated third-party code. Compiler and linker executables are build tools.

## Windows host and installer

| Origin | Version and boundary | Distribution decision |
| --- | --- | --- |
| Microsoft Windows, graphics and audio device providers | Windows 11 x64 system DLLs and local drivers. Dynamic Win32, GDI, DXGI, D3D11 and WASAPI. System x64 Visual C++ runtime as required by the PE imports | Proprietary host terms. No Microsoft redistributable or vendor SDK in either payload |
| [Windows OCR](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr?view=winrt-26100), host fonts and language resources | Installed WinRT service and local packs vary by machine | No copied fonts, models or language packs. Package identity requirements can affect OCR availability |
| [Media Foundation](../../../src/record/mp4.rs) | Host transforms for H.264 and AAC, system MP4 sink and optional driver components. Provider and version depend on the machine | Neither recipe ships an encoder DLL, FFmpeg or x264. No Linux FFmpeg license decision applies to these Windows payloads. Microsoft and driver terms govern the installed components |
| [Inno Setup 7.1.1 x64](https://github.com/jrsoftware/issrc/releases/tag/is-7_1_1) | Installer only. [Compiler inputs](../phase_13/compiler-inputs.txt) and [verified download origin](../phase_13/LICENSE_REVIEW.md). Generated runtime, uninstaller and language data travel with Setup. ISCC and compiler DLLs stay on the build host | [Inno license](https://jrsoftware.org/files/is/license.txt). Preserve copyright and web addresses including About credits for Jordan Russell and Martijn Laan. Preserve [Russian credits](https://raw.githubusercontent.com/jrsoftware/issrc/is-7_1_1/Files/Languages/Russian.isl) for Dmitry Kann. Keep source notices and mark modified upstream source if redistributed. Unmodified compiler runtime, notices and translation credits retained |
| System curl | External process when used for release requests. Version supplied by the host | [curl license](https://curl.se/docs/copyright.html). No curl executable or TLS implementation copied by the reviewed recipes |

The compiler download's signature identifies its publisher. It gives Kirizen no Authenticode signature. A signed update manifest authenticates the release metadata separately.

The remaining codec question on Windows concerns the use of host H.264 and AAC encoding in the intended markets and distribution model. No patent grant follows from Kirizen's MIT license. If that use needs additional rights, evaluate coverage for the specific use or build and label a variant without the affected recording options. Removing files from an already signed package invalidates integrity metadata.
