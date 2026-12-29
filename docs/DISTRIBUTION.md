# Kirizen 0.1.7 for Windows · Early access

See the [English and Russian migration guide](research/release_0_1_7/RELEASE.md). Verify **kirizen-0.1.7-windows-x64-manual-setup.exe** against the signed catalog, then run Setup to migrate the shortcuts and uninstaller together. Older installed clients skip this release. Portable updates keep the standard ZIP name. These instructions supersede the evaluation label and installer filename in the packaged guide.

## Windows 11 x64

Save your work, back up your data and quit the listener and all other Kirizen windows. Keep the installation type. For Setup, use the same per-user location. Existing data in %LOCALAPPDATA%\Kirizen stays in place. If prompted during removal, retain the profile. For Portable, keep the empty kirizen.portable file and the four executables together. Settings can apply a verified newer ZIP when the folder is writable. Never extract over an active installation.

## Experimental Linux · v0.1.6

Use the [v0.1.6 release](https://github.com/Mai-kun/Kirizen/releases/tag/v0.1.6) for the full archive, AppImage and their verification files. Keep each version’s catalog and signature together.

Archive and AppImage users on 0.1.1 must migrate manually once. Extract the full archive in a fresh directory or download the AppImage and grant execute permission. Preserve XDG configuration and data. For new installations see [system requirements](../linux/DEPENDENCIES.md) and [AppImage details](APPIMAGE.md). Only use a trusted installation directory.

## Trust

Settings uses the public GitHub release list for discovery and verifies an Ed25519 signature over the exact update.json bytes before accepting an offer. A signed offer expires after 180 days. Manual checks are the default. Automatic installation requires explicit opt-in. The production key fingerprint is SHA-256
`ab63755dd571e06f30eeeb31e3c9da6f1c1f74c643498d5378b46ef268f31047`. Check it independently before trusting release-1.der from release-metadata.zip.

Download the catalog and its detached signature unchanged. With OpenSSL 3, verify the key fingerprint, signature and your chosen download.

```sh
openssl dgst -sha256 release-1.der
openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey release-1.der -in update.json -sigfile update.json.sig
openssl dgst -sha256 kirizen-0.1.7-windows-x64-portable.zip
```

Replace the example package name with the file you downloaded. Compare its exact name, size and digest to the authenticated catalog. Stop on any mismatch. SHA256SUMS.txt also lists the catalog, signature and metadata archive. A checksum alone cannot establish authenticity. Verify the immutable release with GitHub CLI using `gh release verify v0.1.7 -R Mai-kun/Kirizen`.

Keep backups of the previous release and your own files for recovery. Never trust a test catalog or share a signing key. See the [component inventory](research/release_0_1_7/COMPONENTS.md).
