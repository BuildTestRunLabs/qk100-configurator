# Security

## Report a problem

Please report security problems in private: [Report a vulnerability](https://github.com/BuildTestRunLabs/qk100-configurator/security/advisories/new). Do not open a public issue.

Say which version you use, what happens, and how to repeat it. This is a free project run in spare time, so a reply can take a while. Fixes come in a new release.

## Supported versions

Only the [latest release](https://github.com/BuildTestRunLabs/qk100-configurator/releases/latest).

## What the app does

- It has no internet access, no account and no tracking.
- It runs as your Windows user, without administrator rights.
- It never changes the keyboard's firmware.
- It keeps its files in the two folders listed in the [README](README.md#get-the-app).

The installer downloads Microsoft's WebView2 if your PC does not have it.

## Check your download

Get the app only from [this repository's releases](https://github.com/BuildTestRunLabs/qk100-configurator/releases). It is not signed for Windows, so compare it with `SHA256SUMS.txt`, as the release notes explain.

Releases after 0.2.0 are built by GitHub from the public code, with signed proof of that. To check it, use the [GitHub CLI](https://cli.github.com):

```powershell
gh attestation verify .\qk100-configurator-<version>-setup.exe --repo BuildTestRunLabs/qk100-configurator
```

Earlier releases were built on the developer's PC and have checksums only.
