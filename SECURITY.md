# Security Policy

## Supported versions

Kladde++ is pre-1.0. Only the latest version gets security fixes.

| Version | Supported |
| ------- | --------- |
| 0.1.x   | yes       |

## Reporting a vulnerability

Please report security problems privately, not in a public issue:

- [GitHub Private Vulnerability Reporting](https://github.com/luff-biz/Kladde/security/advisories/new)
  (the repository's "Security" tab → "Report a vulnerability").

Ordinary bugs go to <https://github.com/luff-biz/Kladde/issues>.

These two are the only ways to reach the maintainers; there is no e-mail address or other
contact. (For the maintainers: "Private vulnerability reporting" must be switched on in
the repository's settings – Settings → Code security → Private vulnerability reporting –
before the first release; see the release checklist in CONTRIBUTING.md.)

This is a small project, not a company with a security team – expect a first answer within
a few days, not a guaranteed response time. If a report is confirmed, a fix is prepared and
the disclosure is agreed with you before it is mentioned in release notes. If it is
declined (out of scope, not reproducible …), you get the reason.

## What is especially worth looking at

Kladde++ has a few features whose whole point is a security boundary. Reports about them
are very welcome:

- **The MCP interface** (off by default). An AI assistant connects through a Unix socket in
  the user's runtime folder. Every first connection of a program per session must be
  confirmed in a dialog; the access mode (read only / edit open tabs / open and save files)
  limits what it may do; opening or saving outside shared folders asks every time; hidden
  files, symbolic links, `/proc`, `/sys` and `/dev` are refused. Anything that lets a
  connected program go beyond its mode, avoid the confirmation, or reach "Run" is a
  vulnerability.
- **"Run"** (off by default). It can start programs on the host only after the person has
  granted `--talk-name=org.freedesktop.Flatpak` with `flatpak override` and switched it on
  in the preferences. MCP can never trigger, change or read it; macros never record or play
  it. A way to start a program without an explicit action of the person is a
  vulnerability.
- **File safety**: saving through a temporary file with identity checks, never following
  links out of shared folders, never overwriting a file that changed on disk without
  asking, never deleting for good (only the trash).
- **Untrusted input**: documents, session files, Notepad++ theme, UDL and workspace files,
  shortcut and macro files, `.editorconfig` – parsing them must not crash the editor, hang
  it or write somewhere unexpected.

## Out of scope

- Vulnerabilities in GTK, libadwaita, GtkSourceView, libspelling or the GNOME runtime – please
  report those to the respective projects.
- Problems that need the person to grant extra Flatpak permissions on purpose and then run
  a command they typed themselves.
