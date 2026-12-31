# Security

## Report a problem

Please report security problems privately: open [Report a vulnerability](https://github.com/BuildTestRunLabs/qk100-configurator/security/advisories/new) on GitHub. Do not open a public issue for them.

Say which version you use, what happens, and how to repeat it. Do not send backups or screenshots that show anything private.

This is a free project run in spare time, so there is no promised response time. Fixes go into a new release, and the release notes say what was fixed.

## Supported versions

Only the [latest release](https://github.com/BuildTestRunLabs/qk100-configurator/releases/latest) gets fixes.

## What the app can do on your PC

| Area | What it does |
|---|---|
| Internet | None. No account, no tracking, no update check |
| Rights | Runs and installs as your Windows user, without administrator rights |
| Keyboard | Sends only the commands listed in the [design](docs/superpowers/specs/2026-12-30-qk100-configurator-design.md). It never changes the firmware |
| Files | Keeps backups, pictures and choices in its two folders, listed in the [README](README.md#get-the-app) |
| Start with Windows | Only if you turn it on |

The installer downloads WebView2 from Microsoft if your PC does not have it. WebView2 is Microsoft's own component and follows Microsoft's rules.

## Check your download

The app is not signed. Each release has a `SHA256SUMS.txt`, and its notes explain how to compare it with your download. Get the app only from this repository's releases.

A matching checksum shows that the file is the one published here. It does not prove how the file was built. If you want to be sure of that, [build it yourself](README.md#build-it-yourself).
