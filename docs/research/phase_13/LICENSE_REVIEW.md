# Kirizen 0.1.0 release license and provenance review

**Private evaluation only. Public distribution remains blocked.** This is a static review of the Phase 13 recipes and notice files. The lead supplied the Inno Setup download verification below. Final artifact inspection, advisory status and legal clearance are separate decisions. The [previous review](../phase_12/DISTRIBUTION.md) covers the historical 0.1.2 candidates and MSI.

## What goes into each package

Keep the [MIT license](../../../LICENSE) with Copyright (c) 2026 Mai-kun and the complete [third-party notices](../../../THIRD_PARTY_NOTICES.txt) with every copy of the binaries.

| Artifact | Where to inspect the notices | Additional components to review |
| --- | --- | --- |
| Windows x64 portable ZIP | Archive root alongside four programs, usage guide and empty portable marker | [Portable payload](../../../packaging/candidate.py) only |
| Windows x64 setup EXE | Installed application directory alongside the same programs and guide, without the marker | [Setup and uninstaller](../../../packaging/kirizen.iss), including loader, language resources, icon and LZMA2 support |
| Experimental Linux x86-64 tar.xz | Extracted package root alongside both programs, runtime check and guides | [Native linkage](../../../linux/build.sh) and host requirements |
| Experimental Linux x86-64 AppImage | `usr/share/doc/kirizen/` in the extracted AppDir | [Packaging recipe](../../../linux/package.sh) adds AppRun, desktop entry, SVG and the embedded runtime |

Compare both notice files byte for byte with the reviewed inputs in each delivered payload, including an actual installation. Record the source revision, target, toolchain, build features and artifact hashes. Confirm rights to artwork and any screenshots used in publication. Keep private evidence, previous packages and build tools outside release assets.

## Rust dependencies and update checks

The [root manifest](../../../Cargo.toml) and [lockfile](../../../Cargo.lock) add one registry package to the previous 42. The expected notice inventory is **43 distinct external name/version pairs**, including build, test and platform-specific dependencies. The packaging driver's inventory check compares these pairs and checks the Kirizen copyright. It cannot establish which code is linked or whether every required text is present.

| Input to [release discovery](../../../src/updates.rs) | Change | Notice choice |
| --- | --- | --- |
| [semver 1.0.28](https://docs.rs/crate/semver/1.0.28/source/Cargo.toml) | New version parser. No dependency edge from semver in this lockfile. | MIT option of MIT OR Apache-2.0, added to the shared MIT text |
| [serde_json 1.0.157](https://raw.githubusercontent.com/serde-rs/json/v1.0.157/Cargo.toml) | Existing locked package now used in production. Locked direct dependencies are itoa, memchr, serde, serde_core and zmij. | MIT option of MIT OR Apache-2.0, already listed |
| System curl | Optional external process for release metadata on both platforms | No curl program or library in the payload lists. Check-only policies confer no permission to install. |

Retain the Independent JPEG Group acknowledgment and IJG terms for jpeg-encoder 0.7.1 alongside its MIT text. Preserve the Unicode v3 text for unicode-ident 1.0.27 and the zlib-rs license. Before release, reconcile selected features, crate sources and checksums, copyright notices, compiler runtime code and any additional linked objects against both targets. Review current advisories separately.

## Inno Setup 7.1.1 x64

The lead reported a valid Authenticode signature with subject CN `Pyrsys B.V.` for `innosetup-7.1.1-x64.exe` from the [official release](https://github.com/jrsoftware/issrc/releases/tag/is-7_1_1), matching the [publisher listed by the vendor](https://jrsoftware.org/inno-setup/downloads). Recorded SHA-256 is `8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0`. This identifies the download used for portable installation of the compiler. Kirizen outputs remain unsigned. Record the actual compiler and support files used, especially if overriding `KIRIZEN_ISCC`.

The supplied `license.txt` and [Inno Setup license](https://jrsoftware.org/files/is/license.txt) permit commercial use subject to conditions. Preserve existing copyrights and web addresses in redistributed binaries, including About dialogs. Credit Jordan Russell and Martijn Laan as upstream authors. Product acknowledgment is optional. Retain the original notices and conditions if redistributing source, identify modifications and preserve attribution. Check the generated setup and uninstaller for retained credits, including the [Russian translation by Dmitry Kann](https://raw.githubusercontent.com/jrsoftware/issrc/is-7_1_1/Files/Languages/Russian.isl). Check separate terms for any included third-party code or resources. The compiler itself stays outside both Windows packages.

## Host media and OCR

- **Windows.** The host supplies the x64 Visual C++ runtime, Media Foundation H.264 and AAC transforms, WASAPI and [Windows OCR](../../../src/ocr.rs) with installed languages. GIF encoding uses the locked Rust dependencies. The recipes include no redistributable DLL bundle, language pack or separate encoder. Microsoft [documents a package identity requirement for desktop OCR](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr?view=winrt-26100). Neither the ZIP nor this Inno recipe establishes that identity. Treat observed recognition as environment-specific.
- **Linux.** Both formats use [host desktop libraries](../../../linux/DEPENDENCIES.md) and optional [Tesseract](../../../linux/ocr.c) with local eng or rus data. No model files ship. The [recorder](../../../linux/encode.c) uses host FFmpeg libraries, including GIF, libx264 for H.264 and optional native AAC. [FFmpeg documents the GPL consequence of enabling libx264](https://www.ffmpeg.org/general.html#x264). Capture the actual library versions, build configuration, linkage and modifications. Resolve the [applicable terms](https://ffmpeg.org/legal.html), notices and source or relinking obligations for the combined distribution before shipping either format.
- **Both platforms.** Resolve H.264 and AAC patent and distribution questions for the intended uses and markets independently of software licenses. Reopen the component review before bundling any host runtime, font, encoder, OCR engine or language data.

## Additional AppImage blocker

`appimagetool` is a build tool. The [type 2 runtime](https://github.com/AppImage/type2-runtime) is executable code distributed inside the AppImage. The [previous tool hashes](../phase_12/linux/tools.txt) identify historical inputs only. Retain both current hashes, trusted origins and exact revisions. Verify the runtime signature against a trusted upstream key and reconcile the embedded runtime with that input before relying on extraction results.

The upstream [runtime license](https://raw.githubusercontent.com/AppImage/type2-runtime/main/LICENSE) includes MIT terms for the runtime and identifies statically linked musl, libfuse, squashfuse, zstd and zlib. The [upstream Makefile](https://raw.githubusercontent.com/AppImage/type2-runtime/main/src/runtime/Makefile) also references mimalloc. These mutable sources are leads for inspection. Establish the exact linked set, versions and patches for this binary. The root Rust notices do not cover that set. Supply the matching runtime and library notices and resolve corresponding source and relinking requirements, particularly for static libfuse. Withhold the AppImage until this evidence is complete. The native tarball avoids that runtime and remains subject to the shared gates.

Publication also requires the [security and privacy review](../../SECURITY.md), independent artifact integrity and publisher authentication, and owner authorization. Keep update installation disabled on unqualified routes.
