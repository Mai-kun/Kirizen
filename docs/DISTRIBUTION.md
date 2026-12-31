# Kirizen 0.2.1 · Early access

Read the [release and migration guide](research/release_0_2_1/RELEASE.md) before upgrading. Windows Setup is manual. Portable users can check for updates under About. Use the [signed catalog](research/release_0_2_1/update.json) for all four downloads. Both Linux packages remain experimental.

## Trust

Settings uses the public GitHub release list for discovery and verifies an Ed25519 signature over the exact update.json bytes before accepting an offer. A signed offer expires after 180 days. New Windows profiles check automatically on interactive launch. Existing manual choices stay manual. Stable accepts stable releases only. Early access accepts stable releases and prereleases. Installed Windows updates require a manual Setup launch. Portable automatic installation requires explicit consent. The production key fingerprint is SHA-256
`ab63755dd571e06f30eeeb31e3c9da6f1c1f74c643498d5378b46ef268f31047`. Check it independently before trusting release-1.der from release-metadata.zip.

Download the catalog and its detached signature unchanged. With OpenSSL 3, verify the key fingerprint, signature and your chosen download.

```sh
openssl dgst -sha256 release-1.der
openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey release-1.der -in update.json -sigfile update.json.sig
openssl dgst -sha256 kirizen-0.2.1-windows-x64-portable.zip
```

Replace the example package name with the file you downloaded. Compare its exact name, size and digest to the authenticated catalog. Stop on any mismatch. SHA256SUMS.txt also lists the catalog, signature and metadata archive. A checksum alone cannot establish authenticity. Verify the immutable release with GitHub CLI using `gh release verify v0.2.1 -R Mai-kun/Kirizen`.

Keep backups of the previous release and your own files for recovery. Never trust a test catalog or share a signing key. See the [component inventory](research/release_0_2_1/COMPONENTS.md).
