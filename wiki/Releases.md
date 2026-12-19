# Desktop releases

[[简体中文|Releases-zh-CN]]

## Check the build

**Desktop CI** runs on pull requests and pushes to `main`. It builds and tests on Linux x86-64, Apple Silicon and Windows x86-64. The automation job checks the Wiki, package fixtures, Rust formatting and workflow generation. Run `script/test-desktop-release` on Linux or macOS with Python 3.11 or newer to test release rules locally.

## Publish a version

Only a pushed tag matching `vX.Y.Z` starts the release pipeline. The tag must point at the current `main` tip with all four desktop CI jobs passing. The version, Worms bundle name and `worms` binary must match the desktop manifest. A missing check, an AI implementation in the production dependency check or a failed package check stops publication.

Each runner extracts its archive and checks the editor and launcher. The publisher downloads the draft assets and verifies `SHA256SUMS` before making the release public. It refuses to replace an existing draft or release. Inspect the failed run and any draft before retrying.

## Verify a download

Download the archive and `SHA256SUMS` from the same release. Compare the corresponding line with the result of `shasum -a 256 FILE` or `Get-FileHash FILE -Algorithm SHA256`. The macOS ZIP is ad hoc signed, not notarized. The Linux tarball and Windows ZIP are unsigned. A checksum verifies the bytes, not the publisher's identity.
