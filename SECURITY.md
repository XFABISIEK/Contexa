# Security Policy

## Supported versions

Only the latest release receives security fixes. Please upgrade before
reporting an issue.

| Version | Supported |
| ------- | --------- |
| Latest release | ✅ |
| Older releases | ❌ |

## Reporting a vulnerability

Please **do not** open a public issue for security vulnerabilities.

Report privately through GitHub's private vulnerability reporting
(**Security → Report a vulnerability** on this repository) or by contacting
the maintainer ([@XFABISIEK](https://github.com/XFABISIEK)) on GitHub.

We aim to acknowledge reports within a few days and to ship a fix or a
mitigation as soon as reasonably possible. Please include:

- Contexa version and operating system
- A description of the problem and its impact
- Steps to reproduce, if applicable

## Scope notes for reporters

Contexa is a local terminal app. Relevant surfaces to review:

- **Reads** tool config files and local token-usage logs (read-only; the
  OpenCode SQLite database is opened read-only via the system SQLite library).
- **Writes** only its own state under the OS config dir
  (`settings.json`, `projects.json`, `skills.json`, `texts/`, `snapshots/`)
  plus skills/projects the user explicitly installs or creates.
- **External editor** launches come from the user's own `$VISUAL`/`$EDITOR`.
- **Self-update** downloads a release asset over HTTPS in `curl` and verifies
  it against the SHA-256 digest published with the GitHub Release before
  replacing the executable; a checksum mismatch aborts the update.
- No telemetry and no network calls besides the optional update check.

## Out of scope

- Vulnerabilities in third-party tools whose configs/logs Contexa merely
  reads (report those upstream).
- Issues that require a malicious local configuration already under the
  user's control (e.g. a hostile `$EDITOR` value you set yourself).
